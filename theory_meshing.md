# Theory of meshing, and what our mesher keeps of it

Area: triangle meshes of curved, trimmed faces, with promises about error, topology, quality and count. I read all of `crates/heartwood/src/mesh`. Line numbers are those of the live checkout on 24 December 2026. The probes ran on the frozen copy, whose mesher is the same except for the names of a few number functions.

How to read the marks:

- **[paper]** is stated and proved in the source named beside it.
- **[mine]** is something I worked out. The proof is given or sketched here, and a probe checks the numbers where one is named.
- **[guess]** is something I only suspect.

The laptop was busy with other builds while I measured. Counts, errors and crossings do not depend on that. Times do, so I give the best of many runs, or processor time.

## The short version

1. A cone with a small notch in its side can come out as a flat disc of volume zero, with no warning, at the default settings. This happened to 198 of 300 random notches.
2. The plane triangulator says it fails when loops cross. It accepts about a third of the crossing holes I gave it. Valid bodies with thin slots reach that case.
3. Two faces that never touch can have meshes that pass through each other. Nothing looks for that.
4. The chord is checked at four places per triangle, not proved. I found overshoots of 1.57 times on a free-form face and 1.14 times on a cone.
5. We use 1.36 times the least number of triangles on a sphere, 2.3 to 2.6 times on saddles and about 2.5 times on a torus. A layout in rows with the right steps gets 1.09 times on the torus, so 2.3 times fewer triangles for the same chord.

---

# 1. What the theory says

## 1.1 Words

- **Chord** ε: the largest distance allowed between a triangle and the true surface.
- **Chain**: the points along one edge, joined by straight steps. Both faces at the edge use the same chain.
- **Normal curvature form**: for a small step e in the tangent plane, q(e) is the second fundamental form of e, that is, twice the height by which the surface leaves its tangent plane after the step e. With principal curvatures k1 and k2 and e = (x, y) in the principal directions, q(e) = k1 x² + k2 y².
- **K** = k1 k2 is the Gauss curvature. A piece with K > 0 is a **bowl**, with K < 0 a **saddle**, and with K = 0 it is singly curved, like a cylinder or a cone.
- **Ruling direction**: a direction with q(e) = 0. A saddle has two at each point, a cylinder has one.

## 1.2 How far a triangle is from its surface

**An exact formula.** Let Lf be the linear function that agrees with f at the corners v_i of a triangle, and let λ_i be the weights of a point x with respect to the corners. Then

> f(x) − Lf(x) = − Σ over the three edges of λ_i(x) λ_j(x) · (an average, with positive weights, of the second derivative of f in the direction v_i − v_j over the triangle)

This is Theorem 2.1 of Shayne Waldron, "The error in linear interpolation at the vertices of a simplex" (technical report, Technion, 1996, read in full) **[paper]**. The proof writes f along the segments from x to the corners with Taylor's formula and combines the three remainders.

Three things follow.

*The error depends only on second derivatives along the three edges.* The shape of the triangle matters only through those three numbers.

*A quadratic function is fixed by the three gaps at the middles of the edges* **[mine, simple]**. If f is quadratic then f − Lf = 4(g_a λ_b λ_c + g_b λ_c λ_a + g_c λ_a λ_b), where g_a, g_b, g_c are the gaps at the middles. The function `peak` in `refine.rs` computes the maximum of exactly this. It is exact for quadratics and nothing more.

*A true bound costs little more than the estimate* **[mine]**. Replace each g by G, which is one eighth of an upper bound of the size of the second derivative along that edge over the whole triangle. Then every term in the formula is at most 4 G λ λ, so `max(largest(G), peak(G))` is an upper bound of the error on the triangle. The only new input is a bound on the second derivatives over a cell. The usual source for free-form surfaces is the control net of the derivative surfaces, since a Bezier or B-spline surface lies in the hull of its control points. Daniel Filip, Robert Magedson and Robert Markot, "Surface algorithms using bounds on derivatives" (Computer Aided Geometric Design 3, 1986) is the paper that mesh codes cite for this. I could reach only its abstract, which says that the algorithms rest on upper bounds of the second derivatives of a C² surface.

**If you prefer to keep looking at the middle of an edge.** Let d(t) be the distance along an edge, with d(0) = d(1) = 0, d(½) = g, and |d'''| ≤ M. The parabola through those three values differs from d by at most M·max|t(t−½)(t−1)|/6 = M·√3/216 **[mine, the standard interpolation error]**. So the true maximum on the edge is at most |g| + 0.00802·M, with t running from 0 to 1. The estimate at the middle is therefore good to third order. It is only wrong by much when curvature changes by a large share within one edge.

**In terms of circles.** Marc Khoury and Jonathan Shewchuk, "Approximation Bounds for Interpolation and Normals on Triangulated Surfaces and Manifolds" (arXiv 1911.03424, 2019, read) prove sharp bounds for a triangle whose corners lie on a smooth surface **[paper]**. The distance is at most b − √(b² − r²), where r is the radius of the smallest circle that contains the triangle and b is the radius of the largest empty ball that touches the surface there. The error of the normal is governed by the circumradius instead, and so it is worst for triangles with an angle close to 180°. This is the exact form of the folk rule that long thin triangles are harmless for distance and that blunt ones are bad for shading.

**Exact cases we can use.**

- *Cylinder* **[mine]**. Look along the axis. A triangle becomes a triangle in a circle, and the distance to the wall is largest at the middle of its longest edge. So checking the middles is exact.
- *Cone* **[mine]**. Along a ruling the distance to a cone is linear for a flat triangle, so the largest distance is always on an edge. It is not at the middle of that edge. Between radii r1 and r2 the ratio of the largest gap to the middle gap is 2(r1 + r2)/(√r1 + √r2)² for small angles. That is 1.03 for r2/r1 = 0.5, 1.27 for 0.1, and it tends to 2 towards the tip. `theory_meshing_laws.py` confirms the numbers. There is a closed form for the largest gap, given in change 4, so no sampling is needed.
- *Strip between two chains on a cone or cylinder* **[mine]**. If the greedy walk always advances the chain whose next step has its middle first, then two joined points have overlapping "nearest" zones. The angle between them is at most half the sum of the two steps. With steps √(8ε/r1) and √(8ε/r2) the edge across has a gap of exactly ε for small angles. This is why `strip` needs no error check, and the reason belongs in a comment there.

## 1.3 The least number of triangles

All of this is for small ε, where a surface looks like its second order form.

**Bowls.** For f = (k/2)|x|² the gap at x is (k/2)(R² − |x − c|²), where c and R belong to the circumcircle. An acute triangle therefore has error kR²/2. The largest triangle in a circle is the equilateral one, with area (3√3/4)R². So the largest triangle for chord ε has area

> A = (√27/2) ε/√K = 2.598 ε/√K.

A stretched bowl follows by a linear map, which changes areas and 1/√K by the same factor. Source: Helmut Pottmann, Rimvydas Krasauskas, Bernd Hamann, Kenneth Joy and Wolfgang Seibold, "On Piecewise Linear Approximation of Quadratic Functions" (Journal for Geometry and Graphics 4, 2000, read) **[paper]**. For whole convex bodies the same constant comes from covering the plane with circles, whose least density is 2π/√27 (Fejes Tóth). Peter Gruber, "Asymptotic estimates for best and stepwise approximation of convex bodies IV" (read) shows that good coverings must be close to a regular hexagonal pattern. Steven Hoehner's survey "From circles to convex bodies: approximating curved shapes by polytopes" (arXiv 2512.02379, 2025, read in part) collects the later results. So on a bowl

> N ≥ ∫ √K dA / (2.598 ε), as ε goes to 0.

**Saddles.** The error on a triangle is always largest on an edge, because a saddle has no local maximum inside. So three conditions are left: |q(e)| ≤ 8ε for each edge e. Here is a short proof of the best area **[mine; the result is Pottmann's]**. Take ruling directions as axes, so that q(x, y) = 2kxy with k = √|K|, and put c = 4ε/k. Two edges (a, p) and (b, q) must satisfy |ap| ≤ c, |bq| ≤ c and |(a+b)(p+q)| ≤ c. Write ap = αc, bq = βc, s = aq, t = bp. Then st = αβc² and |s + t| ≤ (1 + |α+β|)c. Twice the area is |s − t|, and (s − t)² = (s + t)² − 4st ≤ ((1 + |α+β|)² − 4αβ)c². This is convex in α and in β, so the maximum is at α, β = ±1, where it is 5c². So

> A = 2√5 ε/√|K| = 4.472 ε/√|K|, with |q(e)| = 8ε on all three edges.

So a saddle needs 1.72 times *fewer* triangles than a bowl with the same |K|. There is a whole family of best triangles, because squeezing one ruling direction and stretching the other keeps q and the area. The same formula holds in Dror Atariah, Günter Rote and Mathijs Wintraecken, "Optimal Triangulation of Saddle Surfaces" (arXiv 1511.01361, read), Theorem 2 **[paper]**.

**Vertices off the surface.** If corners may leave the surface, a bowl needs half as many triangles (Theorem 3 there). For saddles the story has changed three times, and older texts are out of date:

- Pottmann and others (2000) conjectured that corners on the surface are best.
- Atariah, Rote and Wintraecken disproved it. Lifting all corners by the same amount gives area 4.619 ε/√|K|, 3% better. They did not know whether that is the end.
- Robert Burlacu, Lukas Hager and Robert Hildebrand, "Optimal triangulations for piecewise linear approximations of non-convex variable products" (arXiv 2604.04026, April 2026, read in part) settle it. Triangles that need not meet at their corners can reach 6.16. For a *continuous* mesh 4.62 is best among layouts made of one triangle and its half turn, and they conjecture that it is best among all.

For us this means: on saddles, points off the surface can gain at most about 3% in a closed mesh, if that conjecture holds. It is not worth having. On bowls they halve the count, at the price that no vertex lies on the true surface.

**Singly curved faces.** The error depends only on the distance across the rulings. The count grows with 1/√ε and not with 1/ε. A cylinder needs two triangles per step and no point inside. A face with b boundary points, i inner points and h holes has 2i + b + 2h − 2 triangles by Euler's formula, so with i = 0 only the chains decide the count.

**Layouts in rows** **[mine, checked in `theory_meshing_laws.py`]**. Put points in rows, with step s along the row and gap h to the next row, where the gap is measured in the direction conjugate to the row. Put S = |q(s)| and H = |q(h)|.

| Piece | Phase of the next row | S | H | Area in ε/√\|K\| | Times the least |
|---|---|---|---|---|---|
| bowl | half a step | 6ε | 4.5ε | 2.598 | 1.000 |
| bowl | any | 4ε | 4ε | 2.000 | 1.299 |
| saddle | half a step | 8ε | 10ε | 4.472 | 1.000 |
| saddle | any | 8ε | 8ε | 4.000 | 1.118 |
| saddle, our rule | any | 3.84ε | 3.84ε | 1.920 | 2.329 |

The proof for "saddle, any phase": an edge across is e = t·s + h with |t| ≤ 1, and q(e) = t²·8ε − 8ε lies between −8ε and 0. So on a saddle the row and the gap do not share the chord. Each may use all of it, because their errors have opposite signs. That one fact is worth a factor of two. It holds for every row direction that is not close to a ruling.

After rounding the number of points in a row, S is known and the best gap follows:

- bowl, half a step: H = (√(2ε) + √(2ε − S/4))²
- bowl, any phase: H = 8ε − S
- saddle, half a step: H = 8ε + S/4
- saddle, any phase: H = 8ε

**The chains.** In the best layout an edge of a bowl has S = 6ε, so its own gap is 0.75ε. On a saddle it is ε. A chain at the rim of a doubly curved face may therefore use 0.75 of the chord on a bowl and all of it on a saddle.

## 1.4 When a mesh is closed, embedded, and the right shape

Three different properties are often called "watertight".

**Closed** is a statement about numbers in a table. If each edge has one chain, each face's triangles use every chain step once in the right direction, and all other sides of triangles are used twice in opposite directions, then each side in the whole mesh is used exactly twice **[mine, one line]**. No geometry enters. The flat cone below is closed.

**Embedded** means that triangles meet only at shared corners and sides. This needs two further things:

1. *Inside each face*, the polygons of the loops, in the parameter plane, must be simple, must not cross each other, and must be nested as the loops are. Then a triangulation exists (every simple polygon with holes has one), and any triangulation with all triangles turning left covers the region once. The true loops have this property. Their chords need not have it when two edges come closer than about ε.
2. *Between faces*, triangles of different faces must not cross. Two faces whose distance is more than the sum of their errors are safe, because each mesh stays within its error. A plane has error 0. Faces that share an edge have distance 0 there, so for them the angle matters: triangles tilt by an angle of about √(8εk)/2, and a wedge sharper than the sum of the two tilts can fold.

**Isotopic** means that the mesh can be moved to the surface without tearing. Frédéric Chazal and David Cohen-Steiner, "A condition for isotopic approximation" (Solid Modeling 2004, read), Theorem 2.1 **[paper]**: if two closed surfaces are homeomorphic, one lies in a thickening of the other, and it separates the two sides of the thickening, then they are isotopic. A corollary gives a bound in terms of the **local feature size**, the distance from the surface to its skeleton. On a body with sharp edges the local feature size is 0 at the edges, so that corollary says nothing there. The theorem still applies if the thickening is built by hand.

For a B-rep this gives a practical statement **[mine]**. If the mesh is closed, embedded, has a one to one match of faces, edges and vertices with the body, and stays within ε, and if ε is less than half the wall everywhere away from shared edges, then it is isotopic to the body. Everything except the word "embedded" comes from the way a B-rep mesher works. So the crossing test is the one missing piece.

**How the Delaunay methods get it.** Jean-Daniel Boissonnat and Steve Oudot, "Provably Good Surface Sampling and Approximation" (technical report ECG-TR-244104-01, read) insert points until every triangle of the Delaunay triangulation restricted to the surface has a small empty ball. They get a homeomorphic mesh for smooth surfaces when the ball radius is a small share of the local feature size. Siu-Wing Cheng, Tamal Dey and Joshua Levine, "A Practical Delaunay Meshing Algorithm for a Large Class of Domains" (2007, read) handle sharp edges with protecting balls. Their practical version promises less than people say: the output has the right topology once the size parameter is small enough, and the algorithm does not know when that is. Simon Plantinga and Gert Vegter, "Isotopic meshing of implicit surfaces" (2007, read) get isotopy with interval bounds of the gradient alone, without knowing the feature size. That is the style of argument that suits a kernel: test a bound on each cell, and split when it fails.

Cho, Maekawa, Patrikalakis and Peraire, "Topologically Reliable Approximation of Trimmed Polynomial Surface Patches" (1999, abstract only) aim at the same thing for trimmed patches that do not meet each other.

**Chains that meet at a tangent** **[mine]**. Two arcs that leave a vertex in the same direction with curvatures k1 > k2 start with chords that turn by √(8εk1)/2 and √(8εk2)/2. This grows with k, so sampling by chord keeps the order of the two. Rounding the number of steps can break it, because one arc's step may shrink to half. This is why thin crescents cross only for some sizes, and why the failures below look random.

## 1.5 Shape

- Jonathan Shewchuk, "What Is a Good Linear Finite Element?" (2002, read) **[paper]**: small angles spoil the condition of the stiffness matrix. Large angles spoil the gradients. Neither spoils the interpolated values. So "no small angles" is what a solver wants, and "no large angles" is what shading wants.
- Jim Ruppert (1995) and Shewchuk, "Delaunay refinement algorithms for triangular mesh generation" (2002, read) **[paper]**: inserting circumcentres gives all angles above 20.7° when the input has no small angles, with a size within a constant factor of the best. Paul Chew, "Guaranteed-Quality Mesh Generation for Curved Surfaces" (1993, abstract only) promises angles from 30° up on a curved surface. All of them must split boundary segments. In a B-rep a boundary segment belongs to two faces, so the split has to be made on the edge, before or between the face runs.
- François Labelle and Jonathan Shewchuk, "Anisotropic Voronoi Diagrams and Guaranteed-Quality Anisotropic Mesh Generation" (2003, read) do the same in a metric that changes over the plane, with the proof in two dimensions only.

If error is the only goal, **no angle bound is possible** **[mine]**. On a cylinder of radius r and height h the best mesh has triangles of width √(8εr) and height h, so the smallest angle goes to 0 with ε. Asking for 20° there multiplies the count by about h/√(8εr).

## 1.6 Limits a user can set

- **Largest turn θ.** A step turns by at most θ, so S ≤ θ²/k. The count becomes proportional to ∫|K|dA/θ². On a sphere that is 4π/θ² times a constant, whatever the radius. So θ = 0.5 decides the mesh of a small ball, and ε decides the mesh of a large one. They meet at r = 8ε/θ², which is 0.32 for the defaults.
- **Longest edge L.** At least area/(0.433 L²) triangles. This also needs points inside planes and along rulings, which our layouts for flat and singly curved faces do not make.

## 1.7 Cost

A polygon with n points and h holes needs Ω(n + h log h) time. Timothy Chan, "Triangulating a Polygon with Holes in Optimal (Deterministic) Time" (arXiv 2603.21617, 2026, read) reaches it **[paper]**. A sweep that sorts only the k turning points takes O(n + k log k). For round holes k = 2h + 2, so our sweep is optimal there up to a constant. It is not optimal for a comb, where k is n. No simple method is, and the gap is a logarithm.

A triangle takes 46 bytes in our output: 12 for corners, 12 for normals, 4 for the face, and 18 for its share of points and normals. At 10 GB per second for one thread (an assumed value) writing takes about 5 ns per triangle. We measured 21 ns on a cylinder, 54 ns on a ball, 49 ns on a drilled plate and about 100 ns on a torus. So the arithmetic decides the time, by a factor of 4 to 20, and not the memory.

---

# 2. What we built and whether it holds

| # | Property | Where | What gives it | Checked? | Verdict |
|---|---|---|---|---|---|
| 1 | "A mesh of a valid body is closed by construction" | `mod.rs:3` | Shared chains, and Euler's count per face | `want`, `mod.rs` tests | **Holds**, as a statement about the table of triangles. It says nothing about shape (row 2, 5, 6) |
| 2 | The tip of a cone or the pole of a sphere inside a face is found | `face.rs:916` `close_ends` | The sign of the area of the nearest loop. Two chords between the same points have area 0 | No | **Does not hold.** The cone loses its tip (change 1) |
| 3 | After `refine` returns true, all gaps are within the limit | `refine.rs:339` | Nothing: a triangle that cannot be split is skipped and the pass still counts as clean | No | **Does not hold.** It let row 2 through |
| 4 | The sweep "fails when the loops cross" | `triangulate.rs:372` | Nothing. The tests are local to turning points, plus a count and a turn test per triangle. All of them pass where the region is covered twice | In part | **Does not hold.** 23,581 of 82,281 crossing holes accepted (change 2) |
| 5 | Triangles of one face do not overlap | `triangulate.rs`, `face.rs` | Follows from row 4 and all triangles turning left | Turning, yes | **Holds with a gap**, the same gap as row 4 |
| 6 | Triangles of different faces do not cross | nowhere | Only if faces are farther apart than their errors | No | **Does not hold** (change 3) |
| 7 | Chains on a face can be repaired by finer steps | `mod.rs:116` `run` | True loops are apart, so a small enough chord works. Four rounds of 1/8 reach ε/4096 | `bad_faces` | **Holds with a gap**: only for failures that are noticed |
| 8 | Chord on a cylinder: middles of edges are enough | `face.rs:895` `gap` | Section 1.2 | Exact | **Holds** |
| 9 | Chord on a cone: "the estimate is exact" there | `face.rs:822`, `gap` | Nothing. The largest gap is not at the middle | No | **Does not hold.** 1.14 chords found, up to 2 possible in theory |
| 10 | Chord on a cone or cylinder in `strip` and `tip` | `face.rs:369`, `409` | Section 1.2, for small angles | Not needed | **Holds** |
| 11 | Chord on a sphere | `gap`, `inside`, limit 0.98 | The gap depends only on the circumcircle, so it is close to a quadratic | Sampled | **Holds** in 120 cut balls, worst 0.979. Not proved |
| 12 | Chord on a torus | same | Third order term, section 1.2 | Sampled | **Holds with a gap.** `queries.md` has a case with 1.39 chords. Mine: 42 meshes, worst 0.978 |
| 13 | Chord on a free-form face | `over.rs`, `bend.rs`, `ROOM` | A table of curvatures at 2 to 4 places per span. No bound between them | Sampled | **Does not hold.** 1.57 chords (change 4) |
| 14 | The form with absolute curvatures bounds the error | `bend.rs` `bend` | If a positive form is at least \|q\| in all directions over the triangle, the error is at most half the squared radius in that form | At table places only | **Holds with a gap**, and wastes a factor of 2 on saddles |
| 15 | Edge steps keep the chord | `steps.rs:80` `holds` | Exact for circles. Otherwise a cubic from both end tangents | Sampled | **Holds with a gap.** A curve that wiggles between its places can pass |
| 16 | "Half the chord height is left for the other direction" | `mod.rs:441` | 0.75 on bowls and 1 on saddles would be right | | **Holds, but wastes points** |
| 17 | Flipping ends | `refine.rs:138` | Nothing. The comment says so. A limit of 30 per side stops it | Limit | **Not proved**, harmless |
| 18 | Refinement ends | `refine.rs:339` | Budget 40 per triangle + 4000, 40 passes | Yes, returns false | **Holds** by force |
| 19 | Cost O(n + k log k) | `triangulate.rs:5` | Section 1.7 | | **Holds with a gap.** `status` is a `Vec` with insert and remove, so a comb costs O(k²) moves |
| 20 | Joining holes on closed faces is cheap | `cut.rs:243`, `375` | Nothing. `attach` looks at all points per hit, `doors.position` at all doors | | **Quadratic in the worst case** |
| 21 | Signs of areas are right | `orient2d` | Exact sums of products, with the known error bound before them | Yes | **Holds**, barring overflow and underflow |
| 22 | Triangle count is close to the least | `rows.rs`, `free.rs:145`, `face.rs:459` | Section 1.3 | | Cylinder and cone: **yes**. Others: 1.36 to 2.8 times |

## Counts

Chord 1e-3 and angle 1.5, except where noted. "Error" is the worst true distance over 91 places per triangle, divided by the chord. OCCT is OpenCASCADE on the same STEP file.

| Surface | Least | Ours | Ratio | Error | OCCT | Ratio | Error |
|---|---|---|---|---|---|---|---|
| Sphere | 4,837 | 6,624 | 1.37 | 0.95 | 10,108 | 2.09 | **2.06** |
| Torus 3 / 1 | 16,249 | 41,412 | 2.55 | 0.95 | 39,800 | 2.45 | 0.99 |
| Torus 1.5 / 1 | 11,554 | 32,844 | 2.84 | 0.95 | | | |
| Bowl x² + y² | 834 | 1,216 | 1.46 | 0.97 | 5,604 | 6.72 | 0.99 |
| Bowl 9x² + y² | 415 | 626 | 1.51 | 0.96 | 5,248 | 12.66 | 1.00 |
| Saddle x² − y² | 485 | 1,142 | 2.36 | **0.54** | 3,984 | 8.22 | 0.97 |
| Saddle xy | 485 | 1,260 | 2.60 | 0.97 | 3,504 | 7.23 | 1.00 |
| Cubic monkey saddle (1e-2) | 99 | 258 | 2.61 | 0.92 | 728 | 7.35 | 0.87 |
| Cylinder wall 5 × 10 | 316 | 316 | 1.00 | 1.00 | 446 | 1.41 | |
| Cone wall 5 to 0 | 158 | 158 | 1.00 | | 5,280 | 33 | |

The theory in section 1.3 predicts 1.35 for our rule on bowls and 2.33 on saddles. Measured at chord 1e-4: sphere 1.36, saddle 2.32. The prediction is right, so the cause is the rule and not the code around it. On x² − y² half the chord goes unused.

We are far better than OpenCASCADE on free-form faces and cones. **On a torus it makes slightly fewer triangles than we do.**

---

# 3. Changes, worst first

## Change 1. A cone with a small notch becomes a flat disc

**Where:** `face.rs:916` `close_ends`, and `refine.rs:339` `refine`.

**Smallest input:**

```python
body = hw.cone(5, 0, 10) - hw.block(4, 4, 4, at=...)   # an edge of the block dips 0.005 into the side
m = body.mesh(chord=0.01, angle=0.5)                   # the defaults
```

`theory_meshing_notch.py` prints:

```
cone 5, 0, 10, depth 0.005, chord 0.01: valid True, triangles per face [48, 48, 0, 0],
  bad [], closed True, volume 0.000 of 261.799   WRONG
```

`theory_meshing_tip.py` cuts 300 random notches between 0.0001 and 0.05 deep. 198 cones lose their tip. All are reported as closed, with no bad face.

**Why.** Each side of the notch is one chord, so the hole in the side of the cone has two corners and area 0. `close_ends` asks whether the area of the loop nearest the tip is below 0. It is not, so the tip is left out. The base ring is then triangulated as a disc. The gaps are huge, so `refine` tries to split. All points lie on one line in the parameters, so `split_edge` and `split_tri` refuse. `refine` takes the refusal as "nothing to do" and returns true. The triangles of a disc even face the right way for a cone, so `upright` passes too.

**The change has two parts, and both are needed.**

*Part A: find the tip from winding numbers, not from areas.* A cone face without its tip is a region in a ring. The loops of such a region wind around the axis 0 times in total. If the tip is inside, a small circle around it is missing from that sum. So:

> the tip lies in the face exactly when the winding numbers of all loops do not add up to 0.

That is an integer, so no thin or crossing hole can change it.

```rust
Surface::Cone { .. } => loops.iter().map(|l| winding(l, 0)).sum::<i32>() != 0,
```

In `curved`, for cylinders and cones, also drop loops that enclose nothing before `band`, as the sweep already does later. The cone then takes the fast path:

```rust
if matches!(sheet.s, Surface::Cylinder { .. } | Surface::Cone { .. }) {
    loops.retain(|l| l.len() > 2 || winding(l, 0) != 0);
    if loops.is_empty() { return Ok(true); }
}
```

On a sphere the sum is 1 or −1 when exactly one pole is inside, and 0 when both or none are. In the second case the present test has to stay. A loop with two corners on a sphere must keep failing, as it does now, because it may bound nearly nothing or nearly everything. I saw no wrong ball or torus in the same probe.

*Part B: never take a refused split for success.*

```rust
let mut stuck = false;              // at the start of each pass
...
if split { ... } else if worst.1 != NONE || inside_too_far { stuck = true; }
...
if clean { return !stuck; }
```

The face is then retried with finer edges and, at worst, listed in `bad_faces`. Part B may list faces that now pass with a gap of a few percent. To avoid that, set `stuck` only when the gap is more than 1.5 times the limit, and record the worst gap in the mesh (change 4).

**Cost:** none that can be measured.

**Test:** the two probes, as a Rust test over notch sizes from 1e-4 to 0.05 on cones, cylinders, balls and tori, with the volume within 5%. A general net for this kind of fault is cheap: compare the mesh volume and the exact volume in every random body test. I have not run the fix, because tracked files are not mine to change.

## Change 2. The sweep accepts loops that cross

**Where:** `triangulate.rs:374`. The comment "Fails when the loops cross" is not true.

**Smallest input** (`theory_meshing_sweep.rs cross`): the square (0,0) to (6,4) with the hole (1,2), (2,2.5), (3,1.8), (4,2.5), (5,2), (4,1.5), (3,2.2), (2,1.5). The upper side of the hole dips under the lower side near x = 3.

```
hole that crosses itself: sweep says ok, 12 triangles, crosses true
```

With 200,000 random thin crescents, 82,281 cross themselves. The sweep notices 58,700 and accepts 23,581.

**In a body** (`theory_meshing_slot.py`): a plate with a slot 0.006 wide between arcs of radius 5 and 5.188 gives 52 triangles, `closed True`, no bad face, and 12 places where an edge goes through a triangle. 3 of 180 slots do this.

**Why.** The sweep looks at the two chains of an interval of the *region*. It never compares the two chains on both sides of a *gap*. Where the lower side of a hole rises above its upper side, the region is covered twice. The count of triangles still fits and each triangle still turns left.

**The change.** Two chains that run from left to right do not cross exactly when each corner of one lies on the right side of the other over their common range. Every stretch of a chain borders one gap at most, so the total work is one `orient2d` per point.

- Keep, for each neighbouring pair of intervals, the two places where the last comparison stopped.
- When an event changes the pair (an interval starts, ends, splits or joins next to the gap), walk both chains to the event and compare.

```rust
/// Whether the chain below the gap stays below the chain above it up to `to`.
fn apart(&self, mut i: u32, lo: &Chain, mut j: u32, up: &Chain, to: (Vec2, u32)) -> bool {
    loop {
        let (a, b) = (next(i, lo), next(j, up));          // None at the end of a chain
        let low = match (a, b) { /* the one that comes first along x, stop at `to` */ };
        let good = if low { orient2d(at(j), at(b), at(a)) <= 0.0 }
                   else   { orient2d(at(i), at(a), at(b)) >= 0.0 };
        if !good { return false; }
        /* advance i or j */
    }
}
```

`finish` already walks both sides of each piece in order, so the same comparison inside the region can go there for free.

I built the test as a separate pass, `Order` in the probe. **It rejects all 23,581 and all 40,805 rough crescents that the sweep accepts, and it raised no false alarm among 207,434 good holes.**

**Cost:** as a separate pass with its own sorting it takes between 0.4 and 2.4 times as long as the triangulation (1.4 ms for 100,000 points of a disc, 3.5 ms for 1,024 holes of 32). Inside the sweep only the `orient2d` calls remain, about 5 ns per point **[guess]**, or 10 to 20% on planes. A cheaper gate is possible: skip the walk when the boxes of the two stretches are apart in y.

**Test:** the random crescents in the probe against the test of all pairs.

After the change these faces enter the retry with finer edges, which is the right repair.

## Change 3. Faces that never touch can cross

**Where:** nowhere, which is the fault. `mod.rs::run` looks at one face at a time.

**Smallest input** (`theory_meshing_cross.py`): a rod of radius 5 with a round hollow of radius 5 − w.

| Wall w | Chord | Reported | Edges that pierce a triangle |
|---|---|---|---|
| 0.03 | 0.01 | closed, 0 bad | 0 |
| 0.009 | 0.01 | closed, 0 bad | **144** |
| 0.003 | 0.01 | closed, 0 bad | **448** |

The body is valid in all cases. A slicer or a mesh boolean will reject or misread the second and third mesh.

**The change.** A mesh can only cross where two faces are closer than the sum of their errors. So:

1. Put the triangles of curved faces into the existing `bvh.rs` and test them against all triangles that share no corner. Pairs of planes never need a test.
2. For each crossing, note both faces and treat them like bad faces: finer edges *and* a smaller chord inside. A chord of a third of the wall is enough, since the two errors then add up to less than the wall.
3. If crossings remain, return them as `Mesh::crossing_faces`.

Offer it as `MeshOptions { check: bool }`. I would switch it on for file export and off for display, because display does not care.

**Cost:** one tree and one search per triangle, about the time of meshing itself **[guess]**. With `check` off, nothing.

**Documentation, now:** the comment in `mod.rs:3` should say that the mesh is closed, and that it may pass through itself where a wall is thinner than twice the chord.

**Test:** the rod for w from 0.1 down to 0.001.

## Change 4. The chord is an estimate, and the text promises a bound

**Where:** `MeshOptions::chord` says "Largest distance between a triangle and the true surface". `face.rs:895` `gap` looks at the middle of each edge, `inside` adds the centroid. `over.rs` does the same with estimates from a table.

**Evidence** (`theory_meshing_break.py`):

| Face | Case | Worst true distance |
|---|---|---|
| Free form | degree 7 patch, wiggle 4000, chord 0.05 | **1.57 chords**, 11 of 70 triangles |
| Free form | the same patch, wiggle 1500, chord 0.003 | **1.56 chords**, 29 of 772 triangles |
| Cone | seed 2 body 237, chord 0.01 | **1.14 chords** |
| Cone | seed 1 body 18, chord 0.01 | **1.10 chords** |
| Cylinder | 448 meshes | 1.000 |
| Sphere | 120 meshes | 0.979 |
| Torus | 42 meshes (`queries.md` found 1.39) | 0.978 |

The free-form patch is a bowl whose extra curvature is zero at 0, ¼, ½, ¾ and 1, where the table looks. I built it to break the table. An ordinary patch has a milder version of the same fault.

**The change, by surface.**

*Cone: exact, no sampling* **[mine]**. With the axis at the origin, let p and q be the ends of the edge across the axis, d = q − p, A = d·d, B = p·d, C = p·p, r1 = |p|, m = |q| − |p|. The largest gap along the edge is

```rust
cos_half_angle * (r1 - m * B / A - ((C - B * B / A) * (1.0 - m * m / A)).max(0.0).sqrt())
```

It comes from setting the derivative of |p + t d| equal to m. It agrees with dense sampling to 5e-8 on 2,000 random edges (`theory_meshing_laws.py`, part 4). The comment at `face.rs:822` then becomes true, and `inside` is not needed for cones, because the maximum is always on an edge.

*Torus: a bound.* The second derivative of the distance along a unit direction e is k_v e_v² + k_u e_u², with k_v = 1/(r+d) and k_u = cos v/(R + (r+d) cos v). Take the range of cos v over the triangle from its corners, widened by its size over r, bound the sum for each of the three edges, and use `max(largest(G), peak(G))`.

*Free form: a bound per span.* When the table is built, compute the control nets of the second derivatives for each span once and store the largest |L|, |M| and |N| per cell. For a rational patch use the net of the numerator and the least and largest weight. Use these as G. Where G and the estimate g differ by less than 10%, the present path is proved right. Where they differ more, split the *table cell* and not the triangle.

*All surfaces:* store the largest bound in the mesh as `Mesh::deviation`. A user can then see what was reached. No other kernel I know of returns this.

**Cost:** the cone gets faster. The torus pays about ten operations per edge. The free-form net is computed once per span, and I expect less than 5% **[guess]**.

**Test:** `theory_meshing_break.py`, with 91 places per triangle, on random patches with random knots and weights.

## Change 5. Fewer triangles on tori, saddles and bowls

**Where:** `face.rs:435` `steps`, `face.rs:459` `rows`, `free.rs:145`, `rows.rs:41` and `:157`, `bend.rs` `bend`, `mod.rs:441`.

**Evidence that it works** (`theory_meshing_rows.py`): a complete torus in rows, with steps from section 1.3. Every triangle is within the chord at 55 places.

| Torus | Chord | Least | Ours now | OCCT | New layout | Times the least |
|---|---|---|---|---|---|---|
| 3 / 1 | 1e-2 | 1,625 | 4,290 | 4,032 | 1,940 | 1.19 |
| 3 / 1 | 1e-3 | 16,249 | 41,412 | 39,800 | **17,658** | **1.09** |
| 1.5 / 1 | 1e-2 | 1,155 | 3,366 | 3,200 | 1,296 | 1.12 |
| 1.5 / 1 | 1e-3 | 11,554 | 32,844 | | **12,424** | **1.08** |

**The change.**

1. *Torus.* `steps` takes one step for the whole face from the outer radius R + r. The inner side has a smaller circle and gets far too many points. Give each row its own number of points: the smallest number whose own gap is at most 0.75ε on the outer half and ε on the inner half. Keep the number of the last row while it is at most 1.3 times what is needed, and shift the row by half a step. Take the gap to the next row from the formulas at the end of section 1.3. Where two rows have different numbers, use the "any phase" formula. `strip` already joins rows with different numbers.
2. *Sphere.* The same rows. The present split of the chord (0.48 each way) gives 1.36. I expect about 1.1, as on the outer half of the torus **[guess]**.
3. *Free form.* Keep the signs of the form in `bend.rs` beside the absolute form. In `Levels::new`, for cells where the signed determinant is negative and the row direction is not close to a ruling (|xx| at least 0.3 times √|det|), use `gap² = 8ε·0.96/|across|` and `along² = 8ε·0.96/|xx|` without subtracting one from the other. Near a ruling keep the present rule. In `over.rs` and `refine.rs` nothing changes, since they measure real gaps.
4. *Edges.* In `mod.rs:449` use 0.75·chord at a bowl and the whole chord at a saddle, instead of 0.5 for both. Where the two faces differ, take the smaller.

**What it gains:** 2.2 to 2.6 times fewer triangles on tori, about 2 times on saddles, up to 1.3 times on spheres and bowls. Time and memory fall by nearly the same factors, because the cost is per triangle.

**Test:** `theory_meshing_count.rs` as a regression test with the ratio to the least number as the measure: at most 1.25 at chord 1e-3 for spheres, tori and aligned saddles.

## Change 6. Cost with many holes

- `cut.rs:375` `attach` looks at every point of the face for each crossing of the cut line, up to 40 times. Sort the points by distance from the line once and look only at those between the corner and the line. With `quiet_line` that is usually a handful.
- `cut.rs:243` finds the other end of a path with a search through all doors. Store the place of each door when `doors` is sorted.
- `triangulate.rs` keeps the sweep line in a `Vec`. A comb with 100 teeth costs 225 ns per triangle, a disc 35 ns. Keep the `Vec` up to about 500 intervals and use a balanced tree above that.

Processor time for blind holes in one cylinder at chord 0.01 was 600 ns per triangle with 64 holes, 870 with 128 and 1,240 with 480, against 49 ns best time for 100 holes in a plate. So the growth is real but slow at sizes that people draw. That is why this is last.

**Something to look at beside it:** with one worker thread, bodies above the `SPLIT` limit took 20 to 100 times longer in wall time than in processor time while the laptop was busy. A plate with 400 holes took 123 ms and used 1.6 ms. The caller hands the work over and waits for the worker to wake up. Calling the serial path when the pool has one thread would avoid it. I did not test this on a quiet machine.

## Change 7. Options worth offering

| Option | For whom | What it needs |
|---|---|---|
| `chord`, `angle` | display, printing | there already. `angle` is only promised along edges, and the text should say whether faces keep it |
| `longest_edge` | simulation, painting, displacement | points inside planes and along rulings. Count at least area/(0.433 L²) |
| `smallest_angle` up to 20° | simulation | Delaunay refinement per face, with edge splits agreed by both faces first. Not possible at sharp corners of the body, so report those |
| `check` | printing, mesh booleans | change 3 |
| `deviation` as a result | inspection | change 4 |

For display nothing else is needed: normals come from the true surface, so thin triangles do no harm. I would not offer an "aspect ratio" setting. It has no theorem behind it, and `smallest_angle` covers the need.

---

# 4. Beyond the literature

**1. Count as a promise.** The mesher can compute ∫√|K| dA from its curvature table and return the least possible count beside the real one. I found no kernel that states how far its mesh is from the best. It also turns "too many triangles" from an opinion into a test. *Experiment:* compute it for all bodies in the test set. If a face has a ratio over 1.5 and no short boundary explains it, the layout has a fault. *It would be wrong* if boundaries dominate on real parts so much that the ratio says nothing.

**2. Splitting the chord between the two faces of a thin wall.** Crossings between a curved face and a plane can be avoided without finer meshes. A bowl's mesh lies on the inner side of the bowl. So the meshes of two walls that bend the same way both move to the same side, and the wall keeps most of its thickness. The rod with a hollow fails because the cylinder and the ball have different layouts. Give both faces the *same points across the wall* where the wall is thinner than 3ε: project the points of one face onto the other. *Reason to believe:* a ball in a ball had 0 crossings at every wall, down to 0.003, because the points line up. *Experiment:* the rod with projected points at wall 0.003. *It would be wrong* if one crossing remains.

**3. Local proof of isotopy with no feature size.** Take the Plantinga and Vegter idea, but on B-rep faces: a face mesh is isotopic to its face if its projection to the face along the normals is one to one. For that it is enough that each triangle's normal makes less than 90° with all surface normals above it, and that the boundary chain projects without crossing. We compute normals at the corners already. With a bound on the normal over the cell (the same nets as change 4) this becomes a proof for the inside of each face, and change 3 covers the rest. The mesh could then carry the flag "proved to have the shape of the body". *Experiment:* count on 1,000 random bodies how many faces pass at the first try. *It would be useless* if fewer than about 95% pass.

**4. Rows along the best family on saddles.** All best triangles of a saddle are related by squeezing along the rulings. So the row direction is free, and the layout can follow whatever helps elsewhere: rows parallel to a long edge, or rows that keep a half step phase to the neighbouring bowl. The parabolic line between bowl and saddle (the top circle of a torus) is where present rules make the most waste, because the two rules disagree there. *Reason to believe:* the torus rows pass that line with no special case and still reach 1.09. *Experiment:* a free-form patch with a parabolic line across it at 45°. *It would be wrong* if the ratio there stays over 1.3.

**5. Off-surface vertices for display of bowls.** On K > 0 pushing points outward by ε/2 halves the count. Chains must stay on the edges, so only inner points move. *Reason to believe:* Theorem 3 of Atariah and others. *Experiment:* a ball at chord 1e-3, inner points moved out by half the chord: the count should fall towards 0.5 to 0.6 of the best. *Not worth doing* on saddles, where the 2026 paper leaves at most 3% if its conjecture holds.

**6. Winding numbers as a check on every face.** Change 1 uses a sum of integers that no sampling error can touch. The same sum exists for every surface with a period or a pole: cylinder 0, torus 0 in both directions, sphere −1, 0 or 1. Checking it in debug builds before and after `cut` would catch a loop that was lost or turned over, at almost no cost. *Experiment:* switch it on for the random body tests. *It would be wrong* if a valid face breaks it.

---

# Sources that I could not read in full

Filip, Magedson and Markot 1986, Cho and others 1999, Chew 1993, D'Azevedo and Simpson 1989, Clarkson 2006, Bar-Yehuda and Chazelle 1994, and Cheng, Dey and Ramos 2007 were reachable only as abstracts or through the papers that build on them. Sheng and Hirsch 1992 and Piegl and Richard 1995 were reachable only as catalogue entries: both choose a longest edge in the parameter plane from bounds on second derivatives. Nadler 1986 I know only through later papers, which say it treats the L2 error with triangles that need not meet. Boissonnat, Wormser and Yvinec 2008 I know only from its abstract. I did not read Dey's book, the book by Cheng, Dey and Shewchuk, or Kumar and Manocha. Nothing in the changes depends on any of these.

**Patents.** None of the changes needs a patented method that I know of. A search showed US 8,269,770, "Tessellation of trimmed parametric surfaces by walking the surface". I did not read it or check whether it is in force. Someone should look at it before we ship a method that walks along the surface. The older ones that came up (US 5,261,029, 5,377,320 and 5,488,684) date from the 1990s.

# Probes

All in `S/reports`.

| File | What it does |
|---|---|
| `theory_meshing_notch.py`, `theory_meshing_tip.py` | the lost tip of the cone |
| `theory_meshing_sweep.rs` | crossing loops in the sweep, the proposed test, times. `cross` or `time` |
| `theory_meshing_slot.py`, `theory_meshing_cross.py` | meshes that cross themselves |
| `theory_meshing_cross.rs` | the same in Rust, written first and never built |
| `theory_meshing_break.py` | worst true distance on random cut faces and on the hidden wiggle |
| `theory_meshing_least.py`, `theory_meshing_count.rs` | counts against the least number |
| `theory_meshing_rows.py` | the torus in rows |
| `theory_meshing_laws.py` | the numbers behind section 1 |
| `theory_meshing_time.py` | time per triangle |
