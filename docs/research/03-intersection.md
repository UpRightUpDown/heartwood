# Intersection and closest point: the numerics

Research note, 24 December 2026. It covers curve/curve, curve/surface and surface/surface intersection (SSI) and closest point.

Each claim comes from one of four places:

- **Read**: I read the paper's full text.
- **Abstract**: I saw only an abstract, slides or a search extract.
- **Derived**: I worked it out and checked it on random inputs. Residuals were below 1e-12.
- **Measured**: I timed it in Rust 1.100 on an Intel Core Ultra 7 155U, pinned to one core. The laptop was busy, so I quote the fastest of 41 rounds. Medians were 1 to 3 times higher. Treat these as rough sizes.

Statements with no label are standard results that I did not re-check against a source.

[Note 10](10-theory-intersection.md) has the theory of this area with proofs, [note 11](11-theory-splines.md) the theory of evaluation and approximation, and [note 13](13-theory-measures.md) that of the closest point. Where this note was wrong, it has been corrected from them.

## Where the field stands

Two 2026 papers give the best public comparison with commercial kernels.

| Source | Test set | Result |
|---|---|---|
| [Li et al., TOG 45(5)](https://dl.acm.org/doi/10.1145/3806045) (read) | 20 hard NURBS pairs | Parasolid 16.1 ms average, 18/20 correct. OCCT 52.8 ms, 16/20. SISL 11/20. Theirs 33.4 ms, 20/20 |
| [Yang and Jia, TOG 45(5)](https://dl.acm.org/doi/10.1145/3807948) (read) | 1000 NURBS pairs | ACIS 51 ms, 99.2% correct. OCCT 10 ms, 90.6%. Theirs 19 ms, 100% |

The authors chose the test cases, so the ranking may favour them. Still, every kernel takes milliseconds. A certified Newton step on two bicubic patches takes about 50 ns (measured). The time goes into finding branches and into overhead, not into arithmetic.

## 1. Analytic pairs

### The general tool: rule one surface, substitute into the other

Take a line `p(s) = c + s g` with `|g| = 1`. Substituting it into a quadric gives `a s² + 2 b s + e = 0`, so `s = (-b ± sqrt(D)) / a` with `D = b² - a e`. Let `m = c - C`, where `C` is a point on the axis, the apex or the centre.

| Target | a | b | e |
|---|---|---|---|
| Sphere, radius R | 1 | m·g | m·m - R² |
| Cylinder, axis d, radius R | 1 - (g·d)² | m·g - (m·d)(g·d) | m·m - (m·d)² - R² |
| Cone, axis w, half-angle α | (g·w)² - cos²α | (m·w)(g·w) - cos²α m·g | (m·w)² - cos²α m·m |

For a cylinder target, never compute `b² - a e` directly. Use this identity (derived), which avoids the cancellation:

```
D = R² |g×d|² - (m·(g×d))²
```

Use `q = -(b + sign(b) sqrt(D))`, `s1 = q/a`, `s2 = e/q` for the roots, so that `a → 0` (a ruling parallel to a cone ruling) sends only one root to infinity.

### Case table

| Pair | Closed form when | Otherwise |
|---|---|---|
| Plane/plane | Always a line, unless parallel | |
| Plane/sphere | Circle of radius sqrt(R² - h²). Point at h = R | |
| Plane/cylinder | Normal ∥ axis: circle. Normal ⊥ axis: 2, 1 or 0 lines as h <, =, > R. Else an ellipse with semi-axes R and R/\|n·d\| | |
| Plane/cone | β = angle between plane and axis. β > α ellipse (circle at 90°), β = α parabola, β < α hyperbola. Through the apex: point, tangent line, 2 lines | |
| Plane/torus | Normal ∥ axis: circles R ± sqrt(r² - h²), one tangent circle at \|h\| = r. Contains axis: 2 minor circles. Through the centre with tilt asin(r/R) to the equator: 2 Villarceau circles of radius R | Quartic, one square root |
| Sphere/sphere | Circle, or a point at d = R1 + R2 or \|R1 - R2\| | |
| Sphere/cylinder, sphere/cone | Centre on the axis: 0, 1 or 2 circles | Quartic, one square root |
| Sphere/torus | Centre on the axis: 0, 1 or 2 circles, from two circles in the half-plane. Sphere contains a minor circle: centre on the spine tangent line at distance t, radius sqrt(r² + t²). Tangent along it when t = 0 | Quartic, one square root |
| Cylinder/cylinder | Parallel: 0, 1 or 2 lines. Axes meet and radii equal: 2 ellipses | Quartic, one square root |
| Cylinder/cone, cone/cone | Coaxial: circles. Common inscribed sphere: 2 conics. Shared tangent ruling: that line plus a conic. Shared apex: up to 4 lines for double cones, 2 for the half cones that a solid has. Parallel axes with equal half-angles: 1 planar conic | Quartic, one square root |
| Torus/cylinder, torus/cone | Coaxial: circles. Cylinder axis tangent to the spine with radius r: tangent along a minor circle | See below |
| Torus/torus | Coaxial: circles. Otherwise circles only from the profile, cross-section or Villarceau families. [Kim and Kim](https://koreascience.or.kr/article/JAKO200011920959088.pdf) (abstract and figures; the text is Korean) test all 9 pairings with circle/circle and circle/line steps | Degree 8 in general |

[Miller 1987](https://people.eecs.ku.edu/~jrmiller/Papers/GeomAppNPQSIC.pdf) (read) lists the natural quadric configurations. [Shene and Johnstone 1994](https://doi.org/10.1145/195826.197316) and Miller and Goldman 1995 prove the lists complete. I could not get either text, so check the cone rows against them.

### Two conics from a common inscribed sphere

Pipe joints hit this case. Both axes pass through a point O, and both surfaces touch the sphere of radius ρ centred there. For a cylinder `ρ = R`. For a cone with apex at distance `δ` from O, `ρ = δ sin α`. With O as origin and `w` pointing from the apex to O, each surface is (derived):

```
|x|² - ρ² - L(x)² = 0,   L(x) = (x·w + ρ sin α) / cos α     (cylinder: α = 0)
```

Subtracting the two equations gives `L1² = L2²`, so the curves lie in the planes `L1 = L2` and `L1 = -L2`. Intersect either plane with either surface. The test is geometric: do the axes meet, and do the two values of ρ agree, within tolerance?

### Cylinder/cylinder

Rule the cylinder with the smaller radius `r`. Let `n = (w×d)/|w×d|`, let `δ` be the signed distance between the axes along `n`, and measure `t` from `n`. Then (derived):

```
h(t) = δ + r cos t
s(t) = ( -b(t) ± |w×d| sqrt(R² - h(t)²) ) / |w×d|²
branch points: cos t = (±R - δ) / r
```

For δ ≥ 0, the topology follows from three numbers:

| Condition | Curve |
|---|---|
| δ + r < R | Two loops |
| δ + r = R | One node (figure eight). Two ellipses if also δ = 0 |
| R < δ + r and δ - r < R | One loop |
| δ - r = R | One tangent point |
| δ - r > R | Empty |

Sphere/cylinder has the same form. With `q` the distance from the sphere centre to the axis, `D = R² - r² - q² + 2 r q cos t`.

### Removing the square root at branch points

The usual form fails at a branch point because `ds/dt` is infinite there. When `D ≥ 0` on `[t1, t2]` with simple zeros at both ends, substitute:

```
t = (t1 + t2)/2 + τ sin ψ,   τ = (t2 - t1)/2,   ψ in [0, 2π)
±sqrt(D) = τ cos ψ sqrt(G(t)),   G(t) = D(t) / ((t - t1)(t2 - t)) > 0
```

One angle now covers the whole loop, both square root signs included, and the curve is smooth. For cylinder/cylinder with one loop, `G` has a closed form with no cancellation (derived):

```
R² - h² = (R + h) · (r τ²/2) cos²ψ · sinc(τ(1 - sin ψ)/2) · sinc(τ(1 + sin ψ)/2),   t = π + τ sin ψ
```

### Cones

Rule the cone from its apex: `g(t) = cos α w + sin α (cos t u + sin t v)`. Then `e` does not depend on `t`. For cone/sphere, `D = b(t)² - e` with `b` linear in `cos t`, so branch points are `b(t) = ±sqrt(e)`. If the apex is inside the sphere (`e < 0`) there are none, and each nappe carries one loop. For cone/cylinder and cone/cone, `D(t)` is a trigonometric polynomial of degree 2. Its zeros are the roots of a quartic in `tan(t/2)`. Solve that quartic in the Bernstein basis on two half-turn charts, so the point at infinity is never used.

### Tori and other surfaces of revolution

Slice by latitude circles instead of rulings. The circle at tube angle θ has radius `W = R + r cos θ` and height `z = r sin θ`. Several common pairs then reduce to one explicit cosine (derived):

| Other surface | cos φ on the latitude circle |
|---|---|
| Plane, normal (sin β, 0, cos β), offset k | (k - z cos β) / (W sin β) |
| Sphere, centre (c, 0, h), radius ρ | (W² + c² + (z - h)² - ρ²) / (2 c W) |
| Surface of revolution, parallel axis at distance q, radius ρ(z) | (W² + q² - ρ(z)²) / (2 q W) |
| Cylinder, axis perpendicular to the torus axis, through (x0, ·, z0) | (x0 ± sqrt(ρ² - (z - z0)²)) / W |

Branch points are where `cos φ = ±1`. For the plane they are closed form: `sin(θ ± β) = (k ∓ R sin β) / r`. For the sphere they are circle/circle intersections in the symmetry plane. The same trick works for any surface of revolution, including revolved splines.

A torus with a skew cylinder, cone or torus has no such form. Substitute the torus into the implicit equation. For a quadric this gives a curve of bidegree (4,4) in `(tan φ/2, tan θ/2)`, small enough for the implicit method in section 2.

The [QI algorithm](https://hal.archives-ouvertes.fr/inria-00071229) of Dupont, Lazard, Lazard and Petitjean (abstract) handles every quadric pair with near-minimal square roots, but needs exact integer input. CAD input is noisy f64, so use QI as a test oracle, not in the kernel.

## 2. Finding every branch of a general SSI

### What the literature offers

- **Algebraic.** [Yang, Jia and Yan 2023](https://dl.acm.org/doi/10.1145/3618349) (slides) implicitise with moving planes and a Dixon matrix. The topology is correct, but the 2026 comparison clocks it at 0.75 to 16.4 s per case.
- **4D box topology.** [Cheng et al. 2023](https://dl.acm.org/doi/10.1145/3592452) (abstract) isolate all topological cases in a 4D box and beat Parasolid, SISL and IRIT on topology.
- **Topology first.** [Grandine and Klein 1997](https://doi.org/10.1016/S0167-8396%2896%2900024-6) (abstract) find boundary and turning points, connect them, then trace each curve as a boundary value problem. Their criteria fail at tangency.
- **Critical points of distance.** Yang and Jia 2026 compute the winding number of the gradient of the oriented distance on a grid, then subdivide edges where the gradient changes quadrant. Cost does not depend on loop size.
- **Toroidal leaves.** [Park, Son, Kim and Elber 2020](https://doi.org/10.1016/j.cad.2020.102866) (abstract) store osculating toroidal patches in the BVH leaves.

None of the fast methods is a proof. The winding number method samples a grid, and a cell holding a maximum and a saddle has winding number zero. Its 100% score is an observation about 1000 cases.

### An exclusion test with cones of normals

Bound the normals of each patch by a cone with axis `a_i` and half-angle `θ_i`. Let `ω` be the angle between the axes. If

```
θ1 + θ2 < min(ω, π - ω)
```

then the two patches have no closed intersection loop, and every branch moves strictly forward along `d = a1 × a2`.

The proof is short. The condition gives planes through the origin with normals P and Q such that `P·n1 > 0`, `P·n2 > 0`, `Q·n1 > 0`, `Q·n2 < 0`. The curve tangent is `n1 × n2`, and

```
(P×Q)·(n1×n2) = (P·n1)(Q·n2) - (P·n2)(Q·n1) < 0
```

for every pair of normals. The sign never changes, so the curve cannot close. I found no counterexample in 20,000 random cone pairs. This is Hohmeyer's separability test in cone form. Hohmeyer solves two small linear programs on the control normals instead, which is tighter, so use that when the cone test only just fails.

The kernel does not rest on this test. It rules out loops, but not two branches, and it says nothing about where a branch lies. The kernel bounds the derivative of one patch along one parameter instead, and the tangent planes of the other patch. If that derivative is never parallel to a tangent plane, two points of such a parameter curve cannot both lie on the other patch, because the chord between them would be parallel to one. So each parameter curve meets the other patch at most once, and the intersection is a graph over the second parameter. This is theorem 1 of [note 10](10-theory-intersection.md). The short proof with its conditions stands beside `judge_patches` in `crates/heartwood/src/intersect/free/cells.rs`.

Three things follow from either test. All branches in the pair start and end on a patch boundary, so curve/surface intersection finds them all. If there are exactly two boundary points, they are joined and need no tracing to prove it. And there is a safe marching direction for the whole pair: `d` for the cones, and the second parameter for the test of the kernel.

### Small loops

If the normals of the two patches are never perpendicular to one another, a closed loop encloses a point where both surfaces share a normal line (Sederberg, Christiansen and Katz). So solve for all shared normal lines:

```
(S1 - S2)·S1u = 0,   (S1 - S2)·S1v = 0,   n1·S2s = 0,   n1·S2t = 0
```

Let `φ` be the signed gap there and `H = II1 - II2` the difference of second fundamental forms, both taken with the same normal. Near the point the gap is `φ + ½ xᵀHx`. A small loop exists only if `H` is definite with sign opposite to `φ`, and its semi-axes are `sqrt(2|φ| / |λi|)`. Two unit spheres overlapping by 1e-8 meet in a loop of radius 1e-4 (checked). Small loops are far larger than the overlap that causes them.

Splitting both patches at the critical point turns the loop into open arcs, and the exclusion test then succeeds.

### Algorithm

```
ssi(A, B):
  if both analytic:             return table (section 1)
  if one is plane/quadric/torus: return implicit_curve(F = f_B ∘ A)
  work = [(root(A), root(B))]
  while (a, b) = work.pop():
    if boxes separated:         continue                  # certificate: disjoint
    if cone_test(a, b):         open += (a, b, d); continue
    for c in certified_shared_normals(a, b):              # section 3
      if |c.gap| <= tol:        tangent += c              # section 4
      split a, b at c
    if nothing was split:
      if both within tol of one osculating patch: overlap += (a, b)
      else bisect the patch with the larger normal cone
  for (a, b, d) in open:
    ends = boundary(a) ∩ b  ∪  a ∩ boundary(b)            # certified
    pair the ends, tracing along d only when there are more than two
  stitch arcs across shared cell edges, reusing the same end records
```

Every pair leaves the loop with a certificate or a tolerance label. Nothing is dropped because of a depth limit. A pair that hits the limit is returned as `unresolved`, so a missed branch cannot look like success.

**Implicit shortcut.** With a plane, quadric or torus on one side, `F(u,v) = f(S(u,v))` is one scalar Bernstein polynomial. A bicubic patch gives 16, 49 or 169 coefficients respectively. If all coefficients have one sign, the cell is empty. If all coefficients of `F_u` or `F_v` have one sign, the cell has no loop. This replaces a 4D problem with a 2D one.

**Cost.** Per cell pair, box tests take a few nanoseconds and building a sub-patch with its position and derivative boxes takes 32 to 40 ns (measured). A transversal pair that needs 200 cell pairs and 50 chart points should take tens of microseconds in arithmetic. That is an estimate from these numbers, not a measured SSI.

### Curve/curve and curve/surface

Use Bezier clipping for transversal roots: clip against the fat line `d_min ≤ d ≤ d_max`, and bisect when a clip removes less than 20%. When the hodograph cones overlap, find the critical points of distance first and split there, since clipping slows down at tangency. Certify each root with section 3. For line/surface, two planes through the line give a 2×2 system.

## 3. Certified tests that are cheap in f64

Let `F: Rⁿ → Rⁿ`, let `y` be an approximate root and `Y ≈ F'(y)⁻¹`.

**Kantorovich.** Let `η ≥ |Y F(y)|`, `β ≥ |Y|`, and let `M` bound `|F''|` on the cell. If `h = β M η ≤ 1/2`, there is a root within `(1 - sqrt(1 - 2h)) / (β M)` of `y`, and it is unique in a larger ball. Newton already computes `Y` and `Y F(y)`, and `M` comes once per leaf from second differences of the control net. The added cost was too small to measure: 44 to 54 ns for the step, with or without the test. That is a cost figure for the arithmetic, not a finished rigorous implementation.

**Krawczyk.** Compute

```
K(X) = y - Y F(y) + (I - Y F'(X)) (X - y)
```

If `K(X)` lies inside the interior of `X`, there is exactly one root in `X`. If `K(X) ∩ X` is empty, there is none. Get `F'(X)` from the control points of the sub-patch hodograph, which is tight and costs 32 to 40 ns per surface (measured). Avoid naive interval evaluation of the basis.

**Which to use.** Kantorovich proves a root once Newton has converged. Krawczyk proves a region holds none or one, which is what subdivision needs. Test for empty cells with the convex hull first.

**Certifying a curve piece.** Add the equation `d·S1 = k` and let `k` be an interval. If Krawczyk succeeds over the whole `k` interval, one unique smooth arc crosses the box and the tracer cannot have jumped branch.

**Published cost.** [Guillemot and Lairez 2024](https://arxiv.org/abs/2401.17973) (experiments read) track polynomial paths in Rust with AVX intervals. The certified tracker takes typically 2 to 3 times more steps than an uncertified one. It ran 8,300 steps per second on dense cubic systems in 4 variables, about 120 µs per step. A Kantorovich test with stored bounds is over 1000 times cheaper because the bounds are precomputed and the system is small. [Lee 2025](https://arxiv.org/abs/2512.01355) (abstract) gives a priori step sizes, which avoids failed tests.

**Rounding.** You do not need directed rounding. Add a running error term to `|F(y)|`. For a bicubic patch held in local coordinates, `32 u max|P_ij|` with `u = 2⁻⁵³` is a sensible starting constant, but prove it before relying on it. Then round `h` up by a few ulps.

## 4. Tangent and near-coincident surfaces

### Classify by H

At a shared normal with `|φ| ≤ tol`, use the eigenvalues of `H = II1 - II2`:

| H | Contact |
|---|---|
| det H > 0 | Isolated touching point |
| det H < 0 | Two branches cross. Directions satisfy xᵀHx = 0 |
| det H = 0, H ≠ 0 | Not decided by H. It can be a tangent curve along the null vector, a single point, a cusp, or two curves that touch. The terms of higher order along the null vector decide ([note 10](10-theory-intersection.md)) |
| H = 0 | Higher order contact. Test for overlap |

The first two rows match the Dupin indicatrix classification in [Patrikalakis, Maekawa and Cho](https://web.mit.edu/hyperbook/Patrikalakis-Maekawa-Cho/node122.html). That book calls the third row a tangent curve, which is too strong. With noisy input, "det H = 0" must mean `|λ2| L² / 2 ≤ tol` over the feature length `L`.

### Why tolerance and topology conflict here

With `λ = |λ1|`, the zone where the surfaces are within `ε` has half-width `sqrt(2ε/λ)`. For `ε = 1e-8` and relative radius 1, that is 1.4e-4, which is 14,000 times the tolerance.

The equal-radius cylinder case shows the effect. A radius mismatch of 1e-8 separates the branches near the crossing by 2.8e-4 (checked). Yet the exact two-ellipse answer lies within about 1e-8 of both surfaces. The nodal and split answers are both correct to tolerance. The kernel must choose one and store the choice, or two operations will eventually disagree.

### Trace a tangent curve through a regular system

Theorem 4 of [note 10](10-theory-intersection.md) proves this method for every contact with `λ1 ≠ 0`, cusps and touching branches included.

On a tangent curve `n1 × n2 = 0`, so the usual system is singular. Trace the bottom of the gap instead. Let `e1` be the stiff eigenvector of `H`, held fixed for the step. Solve for `(u, v, s, t, φ)`:

```
S1(u,v) - S2(s,t) - φ n2(s,t) = 0      (3 equations)
n2(s,t) · e1 = 0  after replacing e1 by its S1 tangent (S1u a + S1v b)
d · S1(u,v) = k
```

This system is regular whenever `λ1 ≠ 0`. The gap `φ` comes out as a number, so `max |φ| ≤ tol` along the curve is the proof that the edge is tangent. If `φ` changes sign, the true intersection leaves the ridge as two close branches, and the same run detects it.

### Overlaps

Two patches overlap where their distance is at most `tol`. [Yang and Jia 2025](https://dl.acm.org/doi/10.1145/3763308) (slides) define the region that way and compute its boundary `distance = tol` as a two-level optimisation. For analytic pairs, compare parameters: same type, axis and radii within tolerance over the actual face extent. For NURBS, project one patch's control net onto the other surface's osculating patch and bound the difference. Return the overlap as a 2D region bounded by edges, never as a bundle of curves.

## 5. Fast evaluation and bounds

### Evaluation

Extract Bezier patches once, store them in local coordinates, and evaluate those. Knot search and Cox-de Boor recursion then vanish from the inner loop. Measured on a bicubic patch:

| Operation | Time |
|---|---|
| Point and first derivatives, plain Rust | 27 ns |
| The same, AVX2, one point | 9 to 10 ns |
| Point, first and second derivatives, AVX2 | 14 to 16 ns |
| Point and first derivatives, AVX2, 4 parameters at once | 5 to 6 ns per point |
| Newton step for SSI (two evaluations and the solve) | 44 to 54 ns |
| Position only, double-double, AVX2 | 57 ns |
| Point and first derivatives, double-double, scalar | 590 to 750 ns |

The linear-time method of [Woźny and Chudy](https://arxiv.org/abs/1803.06843) does not pay off at any degree that a kernel meets. Up to degree 15 it took 2 to 2.6 times as long as powers of x and 1 − x times stored binomials, with an error of the same size (measured, [note 11](11-theory-splines.md)). For degree 2 to 5, use fixed-size kernels generated per degree. From degree 7 on, use the powers.

### Bounding volumes

Li et al. built full quadtrees over the same surfaces:

| Volume | Build time, height 7 | Total leaf volume, height 7 |
|---|---|---|
| AABB of control points | 71.5 ms | 3.92 |
| OBB from the patch corners | 153.8 ms | 0.071 |
| OBB from principal components | 26,890 ms | 0.071 |
| Convex hull | 4,303 ms | 0.034 |

The corner OBB costs about twice the AABB and is 55 times smaller at that depth. Its volume falls 4 times per level, while the AABB's falls only 2 times. The first axis of the frame is one averaged edge direction, the second is the other made orthogonal, the third is their cross product.

I measured 4 to 5 ns for an AABB of 16 control points and 35 to 46 ns for the corner OBB. So use AABBs for face pairs and upper tree levels, and OBBs for patch leaves. In the OBB frame the thin axis is a slab, the 3D version of a fat line. Store the normal cone in the same node, because section 2 needs both at once. For rational patches, take normals and derivative bounds from the scaled hodograph, not from differences of projected control points.

### GPU

[Krishnamurthy et al. 2008](https://mcmains.me.berkeley.edu/pubs/SPM08gpuSSI.pdf) (partly read) report about 40 times faster than ACIS at tolerance 1e-3. Their total was 0.34 s, of which 0.27 s was evaluation. I found no recent GPU result at CAD tolerances, so do not start there.

## 6. Closest point and inversion

Let `r = S(u,v) - P`. Solve `g = (r·Su, r·Sv) = 0` with

```
J = [ Su·Su + r·Suu   Su·Sv + r·Suv ]
    [ Su·Sv + r·Suv   Sv·Sv + r·Svv ]
```

```
closest(P):
  best = distance to a cached seed, if any
  visit BVH nodes by lower bound dist(P, OBB), skip when bound > best
  at a leaf:
    start from the projection onto the stored osculating torus
    iterate: if J is positive definite, take the Newton step
             else take the Gauss-Newton step (drop the r· terms)
             clamp to the leaf; if on an edge, solve the 1D problem there
             halve the step while the distance does not fall
    best = min(best, result)
```

Skipping by lower bound makes the answer global. The leaf holds only one local minimum if `J` stays positive definite across it. A sufficient test is `λ_min(I) > |r|_max M`, where `I` is the first fundamental form and `M` bounds the second derivatives. Leaves that pass need no further search.

A point near a centre of curvature has a nearly singular `J` and no stable foot point. Return the distance and an `ill-conditioned` flag there, since the distance is still accurate.

Published figures are 43 µs per point for [a geometric strategy method](https://www.researchgate.net/publication/337783673_A_Geometric_Strategy_Algorithm_for_Orthogonal_Projection_onto_a_Parametric_Surface) and 30,000 to 140,000 points per second for [a practical inversion method](https://www.researchgate.net/publication/314146025_Practical_approach_to_inverse_evaluation_of_NURBS_curves_and_surfaces) (both from search extracts, hardware unknown). At 15 ns per evaluation with second derivatives, 1 µs is a fair target with a good seed.

## 7. Representing an SSI curve

### What Parasolid does

The [XT format reference](http://www.13thmonkey.org/documentation/CAD/Parasolid-XT-format-reference.pdf) (October 2006, section read) says Parasolid "represents these curves exactly". It stores two surface pointers, two end limits and a chart. The chart is an array of points on the curve, plus chordal and angular error estimates. A singular point is called a terminator and never lies inside a curve. The chart stops at a nearby "branch point", which shows which branch the curve belongs to. Only positions are transmitted, so surface parameters must be recomputed.

One trap for an importer: the text says the parameter comes from projecting onto the tangent line at the previous chart point. The formulas, `f_i = f_(i-1) cos b_i / cos a_i` and `t_(i+1) = t_i + f_i |P_(i+1) - P_i|`, give the stated C1 continuity only if the projection is onto the chord. Check this against real files.

### Evaluate in one or two Newton steps

Store at each chart point the position, `(u,v,s,t)` and their derivatives along the curve. For parameter `k` in segment `i`:

```
x0 = cubic Hermite interpolant of (u,v,s,t) at k          # error O(h⁴)
solve S1(u,v) = S2(s,t),  d_i · S1(u,v) = k               # d_i = unit chord
  n1 = S1u×S1v, n2 = S2s×S2t, Δ = d_i·(n1×n2)
  x  = ( (n1·S1)(n2×d_i) + (n2·S2)(d_i×n1) + k (n1×n2) ) / Δ
  update (u,v) and (s,t) by projecting x - S1, x - S2 onto each tangent plane
```

`x` is where the two tangent planes meet the parameter plane, so no 4×4 solve is needed. One step takes an error of 1e-5 to about 1e-10. In my test, residuals from a rough start went 7e-2, 1e-4, 1e-10, 6e-17. Choose chart spacing so Hermite plus one step reaches tolerance, and prove it once per segment with Kantorovich.

### Procedural against fitted

A general bicubic pair meets in a curve of degree 324, so any spline is an approximation. Keep the procedural curve as the truth, and cache a fitted cubic for display, export and box tests. Label the cache with a proven bound.

Li et al. bound the Hausdorff distance before fitting. Their polyline step uses Lipschitz constants `L² = max|Su|² + max|Sv|²` and spacing `2ε/L` in each parameter plane. That is safe but dense, because the error is treated as first order. Per segment, the cubic Hermite bound `h⁴ max|c⁗| / 384` needs far fewer points. Use the interval-`k` Krawczyk box from section 3 as the proof, since its width bounds the distance to the true curve.

## 8. Tolerances and precision

Position error across the curve is about `e / sin θ`, where `e` is the evaluation error and `θ` the angle between the normals. XT files normally record a linear precision of 1e-8. With coordinates near 1000, one ulp is 1.1e-13 and `e` is around 1e-12, so the error reaches the tolerance at `sin θ ≈ 1e-4`. In patch-local coordinates of size 1 that point moves to about 1e-7. Moving the origin gains three digits for free.

Escalate on evidence, in this order:

1. f64 with a running error bound. Accept if the certificate passes and `e / sin θ < tol / 10`.
2. Recompute only the residual `S1 - S2` in double-double, keeping the f64 Jacobian. This is Newton with an accurate residual. It costs about 6 times an f64 evaluation, against 60 to 75 times for unvectorised double-double throughout (measured).
3. Switch to the tangent system of section 4. If `sin θ` is tiny, more digits do not help, because the problem is ill-conditioned in the input data itself.
4. Return a tolerant edge with its measured width.

Express every decision as a distance in model space, such as a gap or an offset. Never compare a determinant, discriminant or knot difference with a fixed epsilon. Use one `tol` for coincidence and `tol / 10` for solver convergence, so solver noise cannot flip a coincidence decision.

## What Heartwood should take from this

Ranked by payoff.

1. **Route any pair with a plane, quadric or torus through closed forms or a 2D implicit curve.** Build the case table with the inscribed sphere identity, the latitude circle formulas and the smooth loop angle ψ. I expect this to cover most pairs in mechanical parts, but have no count. Measure it on real models.
2. **Make a test that excludes loops the unit of proof.** This can be the cone test or the sharper one of note 10. Every cell pair ends as `Disjoint`, `Monotone(d)`, `Critical`, `Overlap` or `Unresolved`. Make `Unresolved` a returned error, not a log line.
3. **Split at shared normals, not at midpoints.** Solve the four-equation system once per failing cell pair, certify the roots, and split there. This makes the cost of tiny loops nearly independent of their size.
4. **Store the exact curve as a chart, evaluated by the three-plane Newton step.** Never put a singular point inside a curve. End curves there with an explicit terminator record that names the branch.
5. **Attach Kantorovich to every Newton solve.** Store the second derivative bound per leaf. The cost is close to zero, so there is no reason for an uncertified mode.
6. **Give tangent edges their own type.** Trace them with the five-unknown system and store `max |φ|`. Fillets create these edges constantly.
7. **Record topology decisions near degeneracy.** When both answers are within tolerance, choose the more symmetric one (two ellipses, a tangent line), store it, and let later operations read it.
8. **Work in patch-local Bezier form** with AVX2 kernels for degrees 1 to 5, corner OBBs and normal cones in one leaf struct.
9. **Implement only the double-double residual**, not a second kernel in double-double.
10. **Benchmark against the published sets first.** Reproduce the 20 pairs of Li et al. (Parasolid averages 16.1 ms with 2 failures) and ask Yang and Jia for their 1000 pairs. Targets: 20/20 correct and under 2 ms average.

## Ideas beyond the literature worth trying

I have not tested these, and I may have missed earlier work on some of them.

1. **Proof-carrying intersections.** Save the certificate tree (cell pairs, cones, direction `d`, Newton balls) with the result. A small independent checker can re-verify it in microseconds. After a small parameter edit, re-check the old tree and recompute only the pairs that fail.
2. **Topology as an interval in tolerance.** Report the range of offsets over which the topology is unchanged, using the gaps `φ` at all critical points. "Stable to ±3e-6" tells a Boolean whether its decision is safe.
3. **Generic latitude circles for revolved splines.** The explicit `cos φ` formulas hold for any profile, so revolved NURBS against planes, spheres and parallel-axis surfaces could skip general SSI.
4. **Conic edges with a defect.** Near the inscribed sphere condition, store the two-conic answer plus the measured mismatch. Downstream code gets exact ellipses, and the defect says when to fall back to the quartic.
5. **Hermite charts in ψ.** Use the ψ angle for quartics and an analogous angle near general turning points, so chart spacing need not shrink there.
6. **Batching across face pairs.** Collect cell pairs from a whole Boolean into one queue and evaluate 4 or 8 at a time.
7. **Adversarial tests from the classification.** Generate inputs at each equality in the section 1 tables, move them by ±1 ulp up to ±10 tol, and require the topology to match the exact pencil classification or be labelled within tolerance.
