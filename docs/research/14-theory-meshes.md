# The theory of meshes

Research note 14, December 2026. It covers triangle meshes of curved, trimmed faces: how far a mesh is from the true surface, when it has the right shape, and how few triangles it needs.

A mesh leaves the kernel. It goes to a screen, a printer, a simulation or another program, and nobody there can ask the exact body what was meant. So a mesh has to keep three promises. It is closed, it does not pass through itself, and it stays within the distance that was asked for. The number of triangles then decides the cost of everything that comes after.

A result with a paper beside it comes from that paper, and the list at the end says how much of it was read. "Ours" means worked out for Heartwood. "Not proved" means that there are reasons and tests, but no proof.

## Words

- The **chord** ε is the largest distance allowed between a triangle and the true surface.
- A **chain** is the row of points along one edge of the body. Both faces at the edge use the same chain.
- q(e) is the second fundamental form of a small step e in the tangent plane, twice the height by which the surface leaves the plane. In the principal directions, q(x, y) = k₁x² + k₂y².
- K = k₁k₂ is the Gauss curvature. Where K > 0 the surface is a **bowl**, where K < 0 a **saddle**. Cylinders and cones have K = 0.
- A **ruling direction** has q(e) = 0. A saddle has two at each point.

## How far a triangle is from its surface

**Theorem ([Waldron 1998](https://doi.org/10.1137/S0036142996313154), Theorem 2.1).** Let Lf be the linear function that agrees with f at the corners v_i of a triangle, and λ_i the weights of a point x with respect to the corners. Then

```
f(x) − Lf(x) = − sum over the three edges of λ_i λ_j · A_ij(x)
```

Here A_ij is an average of the second derivative of f in the direction v_i − v_j over the triangle, with positive weights that add up to **one half**.

*Idea of the proof.* Write f along the segments from x to the corners with Taylor's formula and combine the three remainders.

Three things follow (ours):

- The error depends on the second derivatives along the three edges only. The shape of the triangle matters through nothing else.
- A quadratic function is fixed by its three gaps at the middles of the edges, g_a, g_b and g_c: f − Lf = 4(g_a λ_bλ_c + g_b λ_cλ_a + g_c λ_aλ_b). The largest value of this expression is exact for quadratic functions and an estimate for all others.
- A true bound costs little more than that estimate. Replace each g by G, one eighth of an upper bound of |the second derivative along that edge| over the whole triangle. Then each term is at most 4Gλλ, so the largest value of the same expression, on the triangle and on its edges, bounds the error.

The only new input is a bound on second derivatives over a cell. For free-form surfaces it comes from the control points of the derivatives, as [note 11](11-theory-splines.md) explains. [Filip, Magedson and Markot 1986](https://doi.org/10.1016/0167-8396(86)90005-1) is the paper that mesh programs cite for this.

**The middle of an edge (ours).** Let d(t) be the distance along an edge for t from 0 to 1, with d(0) = d(1) = 0, d(½) = g and |d‴| ≤ M. Then |d| ≤ |g| + M√3/216 everywhere. *Proof:* the parabola through the three values differs from d by at most M |t(t − ½)(t − 1)|/6, whose largest value is M√3/216 ≈ 0.008 M. ∎ So looking at the middle goes wrong by much only when the curvature changes by a large share within one edge.

**Circles.** [Khoury and Shewchuk 2019](https://arxiv.org/abs/1911.03424) prove sharp bounds for a triangle with its corners on a smooth surface. The distance is at most b − sqrt(b² − r²), where r is the radius of the smallest circle that contains the triangle, and b the radius of the largest empty ball that touches the surface there. The error of the normal depends on the circumradius, so it is worst for angles close to 180 degrees. Long thin triangles do no harm to the distance, and blunt ones do harm the shading.

### Cylinders and cones (ours)

**On both, the largest distance is on an edge of the triangle.** *Proof.* Take a point x inside the triangle, and the plane through x and the axis. It meets the triangle in a segment. In that plane the wall is a straight line, so along the segment the distance to it is linear. So one end of the segment is at least as far from the wall as x, and the ends lie on edges. ∎

- *Cylinder.* Seen along the axis, an edge is a chord of a circle. So the largest distance is at the middle of the edge that spans the largest angle, and checking the middles is exact.
- *Cone.* The largest distance is not at the middle. For small angles, an edge between the radii r₁ and r₂ has its largest gap 2(r₁ + r₂)/(√r₁ + √r₂)² times above the gap at its middle. That is 1.03 for r₂/r₁ = 0.5 and 1.27 for 0.1, and it goes to 2 at the tip.

There is a closed form for the cone. Seen along the axis, let p and q be the ends of the edge with the axis at the origin, d = q − p, A = d·d, B = p·d, C = p·p, r₁ = |p| and m = |q| − |p|. The largest gap along the edge is

```
cos(half angle) · ( r₁ − m B/A − sqrt((C − B²/A) (1 − m²/A)) )
```

*Proof.* The gap at t is cos(half angle) · (r₁ + mt − |p + td|). Its derivative is zero where |p + td|′ = m. Put s = t + B/A and D² = C − B²/A. Then |p + td| = sqrt(D² + A s²), and the condition gives A s = m sqrt(D² + A s²), so sqrt(D² + A s²) = D/sqrt(1 − m²/A). Insert this. ∎ It agrees with dense sampling to 5e-10.

**Two chains on a cone or cylinder joined by a strip.** Let the chains have the steps θ₁ = sqrt(8ε/r₁) and θ₂ = sqrt(8ε/r₂), so that each keeps the chord. Join them by a walk that always moves on along the chain whose next step has its middle first. Then every edge across keeps the chord as well, for small angles. *Proof.* When two points are joined, the half steps around them overlap, so the angle between them is at most (θ₁ + θ₂)/2. The largest gap of an edge across is θ²/2 · r₁r₂/(√r₁ + √r₂)², and with that angle it is ε. ∎

## The least number of triangles

All of this is for small ε, where a surface looks like its second order form.

**Bowls ([Pottmann and others 2000](https://www.heldermann-verlag.de/jgg/jgg01_05/jgg0403.pdf)).** The largest triangle for the chord ε has the area

```
(√27 / 2) ε / √K  =  2.598 ε / √K
```

*Proof.* For f = (k/2)|x|² the gap at x is (k/2)(R² − |x − c|²) with the centre c and radius R of the circumcircle. So a triangle that contains c has the error kR²/2, and the largest triangle in a circle is the equilateral one. A triangle that does not contain c has less area for its longest edge. A stretched bowl follows by a linear map. ∎ For whole convex bodies the same constant comes from covering the plane with circles, and Gruber shows that good coverings are close to a regular hexagonal pattern. So a bowl needs at least (integral of √K dA)/(2.598 ε) triangles, as ε goes to 0.

**Saddles.** The largest triangle has the area

```
2√5 ε / √|K|  =  4.472 ε / √|K|,   with |q(e)| = 8ε on all three edges
```

The result is Pottmann's, and [Atariah, Rote and Wintraecken](https://arxiv.org/abs/1511.01361) have it as Theorem 2. *A short proof (ours).* A saddle has no largest or smallest value inside a triangle, so the error is largest on an edge, and the conditions are |q(e)| ≤ 8ε for each edge. Take the ruling directions as axes, so that q(x, y) = 2kxy up to a linear map that keeps areas, and put c = 4ε/k. Two edges (a, p) and (b, q) satisfy |ap| ≤ c, |bq| ≤ c and |(a + b)(p + q)| ≤ c. Write ap = αc and bq = βc, and let s = aq and t = bp. Then st = αβc², and |s + t| ≤ (1 + |α + β|)c. Twice the area is |s − t|, and (s − t)² = (s + t)² − 4st ≤ ((1 + |α + β|)² − 4αβ)c². This is convex in α and in β, so it is largest at α, β = ±1. The values there are 5c² for equal signs and 5c² for opposite signs. ∎

So a saddle needs 1.72 times fewer triangles than a bowl with the same |K|. There is a whole family of best triangles, because squeezing one ruling direction and stretching the other keeps q and the area.

**Corners off the surface.** On a bowl, corners that may leave the surface halve the number. On a saddle the story changed twice. Pottmann and others conjectured that corners on the surface are best. Atariah and others found 4.619 ε/√|K| by lifting all corners by the same amount. [Burlacu, Hager and Hildebrand 2026](https://arxiv.org/abs/2604.04026) reach 6.16 with triangles that need not meet at their corners. For a continuous mesh they prove that 4.62 is best among layouts made of one triangle and its half turn, and conjecture that it is best among all. So on saddles there are about 3 percent to gain, and it is not worth having. On bowls the price is that no corner lies on the true surface.

**Singly curved faces.** The count grows with 1/√ε and not with 1/ε. A face with b points on its border, i points inside and h holes has 2i + b + 2h − 2 triangles by Euler's formula. With i = 0, only the chains decide the count.

### Layouts in rows (ours)

Put points in rows, with the step s along a row and the gap h to the next row, measured in the direction conjugate to the row. Let S = |q(s)| and H = |q(h)|.

| Piece | Next row shifted by | S | H | Area in ε/√\|K\| | Times the least |
|---|---|---|---|---|---|
| Bowl | half a step | 6ε | 4.5ε | 2.598 | 1.000 |
| Bowl | anything | 4ε | 4ε | 2.000 | 1.299 |
| Saddle | half a step | 8ε | 10ε | 4.472 | 1.000 |
| Saddle | anything | 8ε | 8ε | 4.000 | 1.118 |

*Proof for the last row.* An edge across is e = t s + h with |t| ≤ 1. The two parts are conjugate, and on a saddle they have opposite signs, so q(e) = 8εt² − 8ε lies between −8ε and 0. ∎ So **on a saddle the row and the gap do not share the chord**. Each may use all of it. A rule that gives each a share, as on a bowl, wastes a factor of two. This holds for every row direction that is not close to a ruling.

A row has a whole number of points, so S is known first, and the best gap follows:

| Piece | Shifted by | Gap |
|---|---|---|
| Bowl | half a step | H = (√(2ε) + √(2ε − S/4))² |
| Bowl | anything | H = 8ε − S |
| Saddle | half a step | H = 8ε + S/4 |
| Saddle | anything | H = 8ε |

**The chains.** In the best layout an edge of a bowl has S = 6ε, so its own gap is 0.75ε. On a saddle it is ε. So a chain at the rim of a doubly curved face may use 0.75 of the chord at a bowl and all of it at a saddle.

*How well this works.* A whole torus in such rows, computed in December 2026, with every triangle within the chord at 55 places:

| Torus | Chord | Least | One step for the whole face | Rows with their own steps | Times the least |
|---|---|---|---|---|---|
| 3 / 1 | 1e-2 | 1,625 | 4,290 | 1,940 | 1.19 |
| 3 / 1 | 1e-3 | 16,249 | 41,412 | 17,658 | 1.09 |
| 1.5 / 1 | 1e-2 | 1,155 | 3,366 | 1,296 | 1.12 |
| 1.5 / 1 | 1e-3 | 11,554 | 32,844 | 12,424 | 1.08 |

*How far today's meshes are from the least* (chord 1e-3, angle 1.5, commit 564cf1c, and OpenCASCADE on the same STEP file):

| Surface | Least | Heartwood | Ratio | OpenCASCADE | Ratio |
|---|---|---|---|---|---|
| Ball of radius 1 | 4,837 | 6,624 | 1.37 | 10,108 | 2.09 |
| Torus 3 / 1 | 16,249 | 41,412 | 2.55 | 39,800 | 2.45 |
| Bowl x² + y² | 834 | 1,216 | 1.46 | 5,604 | 6.72 |
| Saddle x² − y² | 485 | 1,142 | 2.36 | 3,984 | 8.22 |
| Cylinder wall | 316 | 316 | 1.00 | 446 | 1.41 |
| Cone wall to its tip | 158 | 158 | 1.00 | 5,280 | 33 |

A share of 0.48 of the chord for each direction gives 1.35 on bowls and 2.33 on saddles by the formulas above. So the rule makes the difference, and not the code around it.

## Closed, embedded, and the right shape

Three different things are called "watertight".

**Closed (ours, one line).** If each edge has one chain, the triangles of each face use every step of its chains once in the right direction, and all other sides are used twice in opposite directions, then each side in the mesh is used exactly twice. This is a statement about a table of numbers. No geometry enters. A cone that came out as a flat disc with two sides is closed.

**Embedded** means that triangles meet only at shared corners and sides. It needs two further things:

1. *Inside each face* the loops of the chains, in the plane of the parameters, must be simple, must not cross each other, and must be nested as the loops of the face are. Then a triangulation exists, and one whose triangles all turn left covers the region once. The true loops have this property. Their chords need not have it when two edges come closer than about ε. A test that all triangles turn left and that their number is right does **not** show it: where the two sides of a hole cross, the region is covered twice, and both tests pass (ours).
2. *Between faces* no triangles may cross. Two faces that are farther apart than the sum of their errors are safe, because each mesh stays within its error. A plane has the error 0. Faces that share an edge have the distance 0 there, so the angle matters: triangles tilt by about sqrt(8εk)/2, and a wedge sharper than the sum of two tilts can fold.

*A wall thinner than the chord* breaks the second condition in a valid body. A rod of radius 5 with a round hollow of radius 5 − w gives, at the chord 0.01, no crossing for w = 0.03, 144 for w = 0.009 and 448 for w = 0.003.

**Two loops are apart, a test (ours).** Two chains that run from left to right do not cross if and only if each corner of one lies on the right side of the other over their common range. Every stretch of a chain borders on one gap at most. So a sweep can check all gaps, those of the region and those of the holes, with one orientation test for each point.

**The right shape** means that the mesh can be moved to the surface without tearing. [Chazal and Cohen-Steiner 2005](https://doi.org/10.1016/j.gmod.2005.01.005), Theorem 2.1: if two closed surfaces are homeomorphic, one lies in a thickening of the other, and it separates the two sides of the thickening, then they are isotopic. A corollary gives a bound from the distance of the surface to its skeleton. On a body with sharp edges that distance is 0 at the edges, so the corollary says nothing there, but the theorem still applies to a thickening built by hand.

*For a boundary representation (ours, not proved in full).* Suppose the mesh is closed and embedded, its faces, edges and vertices match those of the body one to one, it stays within ε, and ε is less than half the wall everywhere away from shared edges. Then it is isotopic to the body. Away from the edges the theorem gives this. At a shared edge the thickening has to be built for each kind of corner, and that was not written out. All conditions except "embedded" follow from the way such a mesher works, so a test for crossings is the one that is missing.

**Other ways to get there.** [Boissonnat and Oudot 2005](https://doi.org/10.1016/j.gmod.2005.01.004) insert points until every triangle has a small empty ball, for smooth surfaces. [Cheng, Dey and Levine 2007](https://doi.org/10.1007/978-3-540-75103-8_27) protect sharp edges with balls. Their practical version has the right topology once a size parameter is small enough, and the algorithm does not know when that is. [Plantinga and Vegter 2007](https://doi.org/10.1007/s00371-006-0083-6) use bounds of the gradient on each cell and split where the bound fails. That is the style of argument that suits a kernel.

**The tip of a cone and the poles of a ball (ours).** A face on a cone that does not hold the tip is a region in a ring, so its loops wind round the axis 0 times in total. If the tip is inside, a small circle around it is missing from that sum. So the tip lies in the face exactly when the winding numbers of the loops do not add up to 0. On a ball the sum is ±1 when exactly one pole is inside, and 0 when both or none are. These are whole numbers, so a hole without area cannot change them. The area of a loop can be changed by it.

**Chains that leave a corner in one direction (ours).** Two arcs with the curvatures k₁ > k₂ start with chords that turn by sqrt(8εk₁)/2 and sqrt(8εk₂)/2. This grows with k, so steps chosen by the chord keep the order of the arcs. Rounding the number of steps can break it, because one arc's step may shrink to half. So thin crescents cross only at some sizes, and such faults look random.

## Shape of the triangles

- [Shewchuk 2002](https://people.eecs.berkeley.edu/~jrs/papers/elemj.pdf): small angles spoil the condition of a stiffness matrix, and large angles spoil the gradients. Neither spoils the interpolated values. So a solver wants no small angles, and shading wants no large ones.
- [Ruppert 1995](https://doi.org/10.1006/jagm.1995.1021) and [Shewchuk](https://people.eecs.berkeley.edu/~jrs/papers/2dj.pdf): inserting the centres of circumcircles gives angles above 20.7 degrees, if the input has no small angles, with sizes within a constant factor of the best. Such methods split the border. In a solid a piece of the border belongs to two faces, so the split has to be made on the edge.
- If distance is the only goal, no bound on angles is possible (ours). On a cylinder of radius r and height h the best triangles are sqrt(8εr) wide and h high, so the smallest angle goes to 0 with ε. Asking for 20 degrees multiplies the count by about h/sqrt(8εr).

## Limits that a user can set (ours)

- **Largest turn θ.** A step turns by at most θ, so S ≤ θ²/k, and the count goes with the integral of |K| dA divided by θ². On a ball that does not depend on the radius. So θ decides the mesh of a small ball and ε that of a large one. They meet at the radius 8ε/θ², which is 0.32 for ε = 0.01 and θ = 0.5.
- **Longest edge L.** At least area/(0.433 L²) triangles. It also needs points inside planes and along rulings.

## Cost

A polygon with n points and h holes needs at least about n + h log h steps. [Chan 2026](https://arxiv.org/abs/2603.21617) reaches that. A sweep that sorts only the k points where a chain turns back takes O(n + k log k). For round holes k is 2h + 2, so it is as good. For a comb k is about n, and a logarithm is lost.

In 2026 a triangle took 21 ns on a cylinder, 54 ns on a ball, 49 ns on a drilled plate and about 100 ns on a torus (best of many runs on a busy laptop). Writing its 46 bytes would take about 5 ns. So arithmetic decides the time, and fewer triangles save time in proportion.

## What the kernel builds on it

| Part | Rule it has to keep | Because of |
|---|---|---|
| `mesh/mod.rs` | One chain for each edge, used by both faces. "Closed" is promised, and "does not cross itself" only where it was tested | Closed, embedded |
| `close_ends`, `band` in `mesh/face.rs` | The tip or pole is found from winding numbers and never from an area | Tip of a cone |
| `refine` | A split that is refused while a gap is too large is a failure of the face | Distance |
| `Sweep` in `mesh/triangulate.rs` | Chains are compared on both sides of every gap, holes included | Two loops are apart |
| `gap` in `mesh/face.rs` | Middles of edges are exact on a cylinder. A cone uses its closed form. Balls and tori need the bound with G | Distance |
| `strip`, `tip` | The walk goes by the middle of the next step, and needs no check on cones and cylinders | Strip |
| `mesh/bend.rs`, `mesh/over.rs` | Values of curvature at places are an estimate. A promise of the chord needs a bound over each cell | Waldron's formula |
| `steps`, `rows` in `mesh/face.rs`, `mesh/rows.rs` | Each row has its own number of points. On a saddle, row and gap both use the whole chord | Layouts in rows |
| Chains in `mesh/steps.rs` | 0.75 of the chord at a bowl, all of it at a saddle, and the smaller where two faces differ | Chains |
| `MeshOptions::chord` | Its text says "at most" only where a bound is computed, and the mesh returns the largest bound that it reached | Distance |
| Thin walls | Faces closer than the sum of their errors are tested for crossings, or the mesh says that it was not tested | Embedded |

### Which of these rules the mesher keeps

Kept, each with a test that failed before:

- The tip of a cone comes from winding numbers, and a refused split counts as a failure of the face (a4aee39).
- Two chains are compared on both sides of every gap. Of 192,566 pairs of loops that cross, the old sweep took 64,386 for good ones and the new sweep none. It refused none of 207,434 good ones (3da0119).
- Every triangle on a curved face has a bound for its distance, and `Mesh::deviation` returns the largest one. Of 870 random bodies with free-form faces 36 had triangles over the chord height before, by up to 6%. Now none of 5,217 has (137db7f, 5ff5821).
- Every mesh ends. `mesh_within` takes the largest number of points and returns an error beyond it (2672975).

Open:

- **Creases.** Where a free-form surface bends sharply along a line of its parameters, a triangle across that line has no bound. The mesher looks at a few places there and adds an allowance.
- **Free-form faces take longer than before the bound**, 1.3 to 1.5 times as long on large faces and 2.5 to 3.7 times on pieces with a few hundred triangles. About half of the triangles lie across more than one cell of the table, and a third have to be divided to show that they are close enough. Simple shapes that are stored as splines lose the most, up to 14 times, and stay below 8 ms. The way out is to notice that a spline is a plane, a cylinder, a cone, a ball or a ring, and to mesh it as that.
- **A roof whose ridge point stands three times in the net** gets a right mesh at a chord height of 0.1, and one with two bad faces at 0.01 and 0.001. `Mesh::bad_faces` names them.

## Ideas beyond the literature

1. **The count as a promise.** The mesher can compute the integral of √|K| dA from its table of curvatures and return the least possible count beside the real one. No kernel was found that says how far its mesh is from the best. *To refute it:* compute the ratio for all test bodies. If borders dominate on real parts so much that the ratio says nothing, it is useless.
2. **The same points across a thin wall.** Where a wall is thinner than 3ε, project the points of one face onto the other. The mesh of a bowl lies on its inner side. So two walls that bend the same way both move to the same side, and the wall keeps its thickness. A ball in a ball had no crossing at any wall down to 0.003, because the points line up there. *To refute it:* the rod with a round hollow and projected points at w = 0.003. One crossing is enough.
3. **A proof of the shape for each face, without a feature size.** A face mesh has the shape of its face if the projection to the face along the normals is one to one. It is enough that the normal of each triangle makes less than 90 degrees with all normals of the surface above it, and that the chains project without crossing. With a bound on the normals over a cell this is a proof. *To refute it:* count the faces that pass at the first try on 1,000 random bodies. Below about 95 percent it is of no use.
4. **Rows in any direction on a saddle.** All best triangles of a saddle are related by squeezing along the rulings, so the rows may follow a long edge, or keep half a step to the bowl beside them. The rows on the torus cross the line K = 0 without a special case and still reach 1.09. *To refute it:* a free-form patch with such a line across it at 45 degrees. A ratio above 1.3 there would show it.
5. **Winding numbers as a check of every face.** The sum of the last section but one exists for each surface with a period or a pole: 0 for a cylinder, 0 in both directions for a torus. Checked before and after the loops are cut open, it finds a loop that was lost or turned over, at almost no cost. *To refute it:* find a valid face that breaks it.
6. **Corners off the surface for display.** On bowls, moving the inner points outward by half the chord should bring the count to 0.5 to 0.6 of the best. The chains have to stay. *To refute it:* a ball at the chord 1e-3.

## Sources

Read in full:

- S. Waldron, ["The error in linear interpolation at the vertices of a simplex"](https://doi.org/10.1137/S0036142996313154), 1998, read as the report of 1996
- H. Pottmann, R. Krasauskas, B. Hamann, K. Joy, W. Seibold, ["On piecewise linear approximation of quadratic functions"](https://www.heldermann-verlag.de/jgg/jgg01_05/jgg0403.pdf), Journal for Geometry and Graphics 4, 2000
- D. Atariah, G. Rote, M. Wintraecken, ["Optimal triangulation of saddle surfaces"](https://arxiv.org/abs/1511.01361)
- M. Khoury, J. Shewchuk, ["Approximation bounds for interpolation and normals on triangulated surfaces and manifolds"](https://arxiv.org/abs/1911.03424), 2019
- P. Gruber, ["Asymptotic estimates for best and stepwise approximation of convex bodies IV"](https://doi.org/10.1515/form.10.6.665), 1998
- F. Chazal, D. Cohen-Steiner, ["A condition for isotopic approximation"](https://doi.org/10.1016/j.gmod.2005.01.005), read in the version of 2004
- J.-D. Boissonnat, S. Oudot, ["Provably good sampling and meshing of surfaces"](https://doi.org/10.1016/j.gmod.2005.01.004), 2005, read as a technical report
- S.-W. Cheng, T. Dey, J. Levine, ["A practical Delaunay meshing algorithm for a large class of domains"](https://doi.org/10.1007/978-3-540-75103-8_27), 2007
- S. Plantinga, G. Vegter, ["Isotopic meshing of implicit surfaces"](https://doi.org/10.1007/s00371-006-0083-6), 2007
- J. Shewchuk, ["What is a good linear finite element?"](https://people.eecs.berkeley.edu/~jrs/papers/elemj.pdf), 2002, and ["Delaunay refinement algorithms for triangular mesh generation"](https://people.eecs.berkeley.edu/~jrs/papers/2dj.pdf), 2002
- J. Ruppert, ["A Delaunay refinement algorithm for quality 2-dimensional mesh generation"](https://doi.org/10.1006/jagm.1995.1021), 1995
- F. Labelle, J. Shewchuk, ["Anisotropic Voronoi diagrams and guaranteed-quality anisotropic mesh generation"](https://people.eecs.berkeley.edu/~jrs/papers/aniso.pdf), 2003. The proof is for two dimensions only.
- T. Chan, ["Triangulating a polygon with holes in optimal (deterministic) time"](https://arxiv.org/abs/2603.21617), 2026

Read in part: R. Burlacu, L. Hager, R. Hildebrand, ["Optimal triangulations for piecewise linear approximations of non-convex variable products"](https://arxiv.org/abs/2604.04026), 2026, and S. Hoehner, ["From circles to convex bodies: approximating curved shapes by polytopes"](https://arxiv.org/abs/2512.02379), 2025.

Only the abstract was read, and nothing here depends on them: Filip, Magedson and Markot 1986, [Cho, Maekawa, Patrikalakis and Peraire 1999](https://doi.org/10.1006/gmip.1999.0483) on trimmed patches, and [Chew 1993](https://doi.org/10.1145/160985.161150) on angles from 30 degrees up on curved surfaces.

US patent 8,269,770, "Tessellation of trimmed parametric surfaces by walking the surface", came up in a search. It was not read, and nobody checked whether it is in force. Someone should do so before Heartwood uses a method that walks along the surface.
