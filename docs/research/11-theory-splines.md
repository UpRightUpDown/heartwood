# The theory of splines

Research note 11, December 2026. It says which statements about NURBS curves and surfaces can be proved from their control points, and how many control points a fit needs.

A free-form face can do anything between two samples. So a kernel that looks at points can be wrong anywhere. What makes splines usable is that a few numbers bound the whole piece: its box, its derivatives, its normals and its distance to a point. The solvers in [note 10](10-theory-intersection.md) and [note 13](13-theory-measures.md) stand on these bounds.

A result with a paper beside it comes from that paper, and the list at the end says how much of it was read. "Ours" means worked out for Heartwood. "Standard" means textbook knowledge. `eps` is 2⁻⁵³, and lengths are in millimetres.

## The form, and why it is stable inside a span

A spline of degree p is a polynomial on each interval between knots. Every polynomial F of degree p has exactly one symmetric function f(t₁, …, t_p) that is affine in each argument and gives f(t, …, t) = F(t). It is called the blossom (Ramshaw, standard). The control points of a spline are the blossom at p knots in a row. The control points of a Bézier piece on [a, b] are the blossom with p − i arguments a and i arguments b.

De Boor's recurrence and knot insertion both replace one argument at a time. If t lies between two knots r < s, then t = (1 − x) r + x s with x = (t − r)/(s − r), and the new value is the same mixture of two old values. Inside the span all these factors lie in [0, 1]. Three things follow:

- **The hull.** The point is a convex combination of the control points of its span.
- **Stable evaluation.** Each step is a convex combination, so an early error is never made larger later.
- **Stable knot insertion.** New control points are convex combinations of old ones. This covers cutting a spline into Bézier pieces.

All three fail outside the span, because one factor is negative there.

A knot of multiplicity m leaves p − m continuous derivatives. With m = p the curve is only continuous. With m = p + 1 it jumps, unless two control points are equal. A run of p + 1 knots that differ by less than the rounding of a parameter is a jump as well: the curve crosses the gap inside an interval that no parameter can resolve (ours).

## Rational curves and surfaces

A rational patch is S = X/w with polynomial patches X and w.

**The hull needs positive weights.** S is the mean of the control points P_i with the factors w_i B_i / w. They add up to one, and they are not negative if all w_i > 0. Positive weights are enough and not necessary for w > 0. A quadratic with the weights 1, −0.5, 1 has w = (1 − x)² − x(1 − x) + x², which is at least 1/4. So refusing negative weights refuses some good curves. STEP refuses them too.

**Bounds for derivatives (ours, elementary).** S′ = A/w² with the polynomial A = X′w − Xw′. The next derivatives have the numerators A′w − 2Aw′ and so on. Write numerator D and denominator V with the same degree and with Bernstein coefficients d_k and v_k > 0. Then

```
D/V = sum(v_k B_k (d_k/v_k)) / sum(v_k B_k)
```

is a convex combination of the ratios d_k/v_k. So these ratios bound the derivative for every choice of positive weights, and the gap falls by four when a piece is halved. Measured on random patches, the bound was 1.01 times the true value on average without weights, 1.10 times with weights over a factor of 3, and 3.0 times over a factor of 10,000.

Simpler bounds are weaker. [Floater 1992](https://doi.org/10.1016/0167-8396(92)90014-G) has |S′| ≤ n (w_max/w_min)² max|P_{i+1} − P_i|. A conjecture replaces the squared ratio with the largest ratio of neighbouring weights. [Mao Shi](https://arxiv.org/abs/2510.17300) gives a counterexample of degree 7, with 7.7065 against a conjectured bound of 7.7018. [A later abstract](https://arxiv.org/abs/2607.10425) says that the conjecture holds up to degree 6. A kernel that accepts degree 7 must not use it.

**The direction of the derivative.** For normals only the direction of S_u matters, so the factor 1/w² can be dropped. [Saito, Wang and Sederberg 1995](https://doi.org/10.1016/0167-8396(94)00023-L) call the numerator a scaled hodograph. For a patch of degree m by n it has degree 2m − 2 by 2n, because the leading terms cancel.

## Cones of normals

A normal cone answers with a proof whether a piece can have two normals that differ by more than some angle. Many steps rest on that: a line crosses a piece once, two pieces cannot meet in a loop, a direction leaves a face everywhere.

**From two cones of derivatives to one of normals (ours).** Suppose every S_u lies within the angle α of the unit vector a, and every S_v within β of b. If

```
s = sqrt(sin²α + sin²β + 2 sin α sin β |a·b|) / |a × b|  <  1
```

then every normal lies within asin(s) of the direction of a × b.

*Proof.* A normal n is perpendicular to a vector within α of a, so |n·a| ≤ sin α, and in the same way |n·b| ≤ sin β. The part of n in the plane of a and b has the length sqrt(x² + y² − 2xy a·b)/|a × b| with x = n·a and y = n·b, and that is at most s. As s < 1, the normal never lies in that plane. The allowed pairs of S_u and S_v form a connected set, so the normal stays on the side of a × b. ∎

Now one needs vectors whose combinations with factors ≥ 0 give every S_u. There are four ways:

| Vectors | Enough for | Under halving |
|---|---|---|
| Steps P_{i+1,j} − P_{i,j} | Polynomial patches | Closes |
| Steps within a row | Weights that are a product r_i c_j (ours) | Closes |
| Steps P_ij − P_kl for all i > k and all j, l | All positive weights (ours) | **Does not close** |
| Bernstein coefficients of A | All positive weights | Closes |

*Proof of rows two and three.* A is the sum over pairs with i > k of w_ij w_kl (P_ij − P_kl)(B_i′B_k − B_iB_k′) C_j C_l. The factor in the second bracket is ≥ 0, because B_i/B_k is a constant times (x/(1 − x))^(i−k) and rises. If the weights are a product, S is a mean over j, with factors that do not depend on u, of rational curves in u. So only pairs with j = l appear. ∎

*Why the third row is useless.* Take the flat unit square with the weights 1, 1, 1 and 1 + e. Every normal is z. The steps between all pairs in u are (1, 0), (1, 1) and (1, −1), with a half angle of 45 degrees, and the same holds in v. The formula gives exactly 1, so there is no cone. A quarter of the square has steps of the same shape, so halving never helps. The scaled hodograph is A = (1 + ev, e v(1 − v)), whose direction turns by about e/4 (ours). A weight of 1.001 in one corner takes the cone away from the first method and moves the second by 0.00025 rad.

Measured half angles for a bicubic patch whose weights are 2 percent off a product (commit 564cf1c, December 2026): the scaled hodograph gave 0.2217, 0.1098, 0.0550 and 0.0275 after 0, 1, 2 and 3 halvings, against true values of 0.2190, 0.1097, 0.0549 and 0.0275.

Weights that are not a product are common. A ruled surface between two arcs of different angles has them, and so has almost every loft.

**No cone is not an answer.** A failed proof says nothing about the surface. A function that asks "do all normals leave this direction?" needs three answers: yes, no with a place where they do not, and not decided.

**Small angles.** An angle computed from 1 − cos is lost below 1.5e-8, because the cosine rounds to one. The chord between unit vectors keeps it: a chord c belongs to the sine c sqrt(1 − c²/4) (ours).

## How far the control net is from the shape

For a polynomial piece, the distance to the control polygon is at most a constant times the largest second difference of the control points, and the constant depends on the degree only. [Nairn, Peters and Lutterkort 1999](https://doi.org/10.1016/S0167-8396(99)00026-6) give the sharp constant, and [Reif 2000](https://doi.org/10.1016/S0167-8396(00)00014-5) the best one in other norms. Second differences fall by four when a piece is halved, so the distance does too. This is why splitting works everywhere in the kernel. For a rational piece the same holds for X and w, and halving also makes the weights even.

**The height of a chord.** [Filip, Magedson and Markot 1986](https://doi.org/10.1016/0167-8396(86)90005-1) bound the distance from a surface to a triangle by (M_uu a² + 2 M_uv ab + M_vv b²)/8. The M are upper bounds of the second derivatives over the triangle. Values at a few places are not bounds, and the theorem says nothing about them. [Note 14](14-theory-meshes.md) goes on from here.

## Conditioning

**B-splines.** The condition number of the basis says how much a control point can change when the curve changes by one. For the order k = p + 1 it is at most k 2^k, whatever the knots are ([Scherer and Shadrin 1999](https://doi.org/10.1006/jath.1998.3310)). [Zhong](https://arxiv.org/abs/2606.12270) improves the growth to 3 · 2^k sqrt(k) (3 + log k). For degree 3 the first bound is 64, and for degree 15 about one million. Two things follow (ours):

- A fit with B-splines is safe with any spacing of knots, as far as the basis goes. At degree 15 up to six digits may be lost.
- Two nets of degree 15 can describe curves that agree to 1e-10, while their control points differ by 1e-4. So comparing control points can prove that two surfaces are the same, and it cannot prove that they differ.

[De Boor](https://ftp.cs.wisc.edu/Approx/bsplloccond.pdf) shows that this is a property of the basis on all of its knots. On one interval alone the basis is well conditioned only if enough knots stay near it.

**The Bernstein basis.** [Farouki and Goodman 1996](https://doi.org/10.1090/S0025-5718-96-00759-4) prove that no other basis of polynomials that are ≥ 0 on [0, 1] has smaller root condition numbers for all polynomials. Powers around the middle, (x − 1/2)^i, take negative values and are outside the theorem. On a short interval they can be as good.

**Solving for control points.** The matrix of an interpolation problem with B-splines is totally positive, and [de Boor and Pinkus 1977](https://doi.org/10.1007/BF01399609) prove that such a system may be solved without changing the order of its rows. Each data point has to lie inside the support of its own B-spline, which is the rule of Schoenberg and Whitney.

**Least squares.** [Shadrin 2001](https://doi.org/10.1007/BF02392832) proves that the least squares projection onto splines is bounded by a number that depends on the degree only. So such a fit is worse than the best possible one by a fixed factor at most, with any knots. The theorem is about integrals. A fit to samples is covered only when each span has enough of them.

## Beyond the border

To extend a patch past its first knot, one evaluates the blossom outside the span. At the distance ρ of one span outside, the absolute values of the Bernstein polynomials add up to (1 + 2ρ)^p, because the sum of C(p, i) ρ^i (1 + ρ)^(p − i) is that power (ours). For ρ = 0.1 this is 1.73 at degree 3 and 15.4 at degree 15. So a short extension is well conditioned.

The extended strip can still be a bad surface. The curve x = u + 25u² is regular on [0, 1], and its derivative is zero at u = −0.02. So a kernel has to prove along the whole border that the strip does not fold. A fixed number of places is not enough, because the number of places where it can fold grows with the number of spans. A proof is at hand: if the normals of the strip and of the first span together fit into a cone of less than 90 degrees, the strip does not fold.

## When a joint is smooth

Two patches share a border row. Let C(t) be this row as a curve in four dimensions, with the points of space c = C/w. Let L(t) and R(t) be the next rows on the left and on the right, with the points l and r.

**Theorem (ours).** Assume that all weights are positive and that c′, c − l and r − c are not zero, nor parallel to c′ in the last two cases. The tangent planes on both sides agree at t if and only if

```
det[C, C′, L, R](t) = 0
```

*Proof.* The one-sided derivatives across the border have the directions c − l and r − c. Subtract multiples of C from the other three columns. The determinant becomes, up to its sign, the product of the four weights C, C, L, R times c′ · ((l − c) × (r − c)). That is zero exactly when c′, l − c and r − c lie in one plane. ∎

For rows of degree q the determinant has degree at most 4q − 2, because the leading terms of C and C′ cancel. So "no crease" is a statement about at most 4q − 1 numbers for each span. It is exact and needs no small offset in the parameter. Comparing normals a small step to both sides of the joint is no replacement: with a step of 2e-9 of the domain, a bend of radius 0.5 in a sheet of one metre looks like a crease.

The determinant is also zero for a surface that folds back on itself. A second sign excludes that: c′ × (c − l) and c′ × (r − c) must point to the same side. The sine of the angle between the two normals is |c′| |c′·(λ × μ)| / (|c′ × λ| |c′ × μ|) with λ = l − c and μ = r − c.

## Rounding in an evaluation

For the algorithm of de Casteljau in degree n, the computed value is off by at most γ(3n) · sum|b_j| B_j(x), where γ(m) = m eps/(1 − m eps) (stated by [Hermes](https://arxiv.org/abs/1806.05145) after [Mainar and Peña 1999](https://doi.org/10.1023/A:1019190220312)). A kernel that computes the values of the basis first and then takes the sum has a bound of the same kind, of about 4p + 4 units (ours). All terms are positive, so each value of the basis has a small relative error.

**What the bound leaves out (ours).** It takes x and 1 − x as given. In truth x = (t − a)/(b − a) is rounded first. Near the right end of a span x is close to one, and 1 − x keeps an absolute error of `eps`. This equals moving the parameter by one unit of rounding. For even weights nothing is lost. For a rational piece the speed can be p times the ratio of two neighbouring weights, so with weights over a range of 10⁶ up to six digits are lost just before a knot. Computing y = (b − t)/(b − a) beside x avoids this, because b − t is exact near b. If x + y differs from one by a unit, a rational point does not change, because the factor cancels.

**Faster methods.** [Woźny and Chudy 2020](https://arxiv.org/abs/1803.06843) evaluate a rational Bézier curve with a number of operations that is linear in the degree. Their comparison is with de Casteljau's algorithm. Measured in December 2026 on a busy laptop with a Core Ultra 7 155U, one point on one rational piece, with the error in units of `eps`:

| Method | Degree 5 | Degree 9 | Degree 12 | Degree 15 |
|---|---|---|---|---|
| Triangle of the basis | 15.6 ns, 2.9 | 38.7 ns, 3.4 | 56.6 ns, 4.2 | 81.6 ns, 4.2 |
| Powers of x and 1 − x, times stored binomials | 11.7 ns, 3.3 | 19.1 ns, 3.4 | 25.4 ns, 4.2 | 32.4 ns, 4.3 |
| Woźny and Chudy | 23.0 ns, 3.4 | 46.1 ns, 4.1 | 64.5 ns, 4.7 | 82.8 ns, 4.5 |
| Horner around the middle of the piece | 5.5 ns, 3.9 | 9.4 ns, 9.5 | 13.3 ns, 18.1 | 17.2 ns, 53.9 |

So up to degree 15 the second method is the one to use from degree 7 on. All its terms are positive, so the same bound holds. Horner is fastest, but it has negative terms and its error grows. It suits pictures and starting values, and not a proof that counts on a few units.

## How many pieces a fit needs

**The order.** The error of the best spline of degree p with largest gap h is O(h^(p+1)) for smooth functions (standard). No method that fits each coordinate as a function of a fixed parameter does better.

| Piece | Error on a piece of length h | Pieces for a circle of radius 10 at 1e-7 (ours) |
|---|---|---|
| Cubic Hermite | h⁴/384 times the 4th derivative | 142 |
| Quintic Hermite | h⁶/46080 times the 6th derivative | 23 |
| Degree 7 with position and first derivative at the ends and 4 inner points | 7.45e-5 h⁸/40320 times the 8th derivative | 5 |

The constant of the last row is the largest value of x²(1 − x)² |(x − x₁)…(x − x₄)| with the best inner points. Without the two conditions at the ends the best constant would be Chebyshev's, 2 · 4⁻⁸ = 3.05e-5, and pieces could be 12 percent longer. So this scheme is close to the best of its degree.

Pieces for a full turn of a ball of radius 2 that rolls between crossed cylinders of radius 20 and 8 (computed, December 2026):

| Method | Pieces at 1e-7 | Rows of points | Pieces at 1e-9 | Rows |
|---|---|---|---|---|
| Cubic Hermite | 151 | 302 | 478 | 956 |
| Quintic Hermite | 34.3 | 103 | 73.8 | 221 |
| Degree 5, 2 inner points | 23.8 | 95 | 51.2 | 205 |
| Degree 7, 4 inner points | 9.8 | 59 | 17.4 | 105 |
| Degree 9, 6 inner points | 6.1 | 48 | 10.1 | 81 |

Fewer pieces are worth more than a faster evaluation. For a quarter turn, a fit with 48 cubic pieces is cut by a plane in 3.1 ms, and one with 3 pieces of degree 7 in 0.8 to 0.9 ms, with a smaller error. The closest point takes 30 µs instead of 18.

**Geometric Hermite interpolation.** A curve has no natural parameter, so the parameter is an extra freedom. [De Boor, Höllig and Sabin 1987](https://doi.org/10.1016/0167-8396(87)90002-1) match position, direction and curvature at both ends with one planar cubic, with an error of O(h⁶) and not O(h⁴). The curvature must not vanish and h must be small. The two quadratic equations have between zero and three positive solutions, and they become singular for small h. Schaback shows that the order survives a simple zero of the curvature if the right solution is chosen. [Kozak](https://arxiv.org/abs/2012.01049) proves for the plane that a polynomial of degree n can pass through 2n points of convex data. In d dimensions the conjecture of [Höllig and Koch](https://doi.org/10.1016/0167-8396(96)00004-0) expects n + 1 + floor((n − 1)/(d − 1)) points.

*Why this helps a kernel little (ours).* The gain is one point for every d − 1 degrees. In space a cubic goes from order 4 to 5. The rows of a blend surface all share one parameter, so they act as one curve in about ten dimensions, and there the gain is zero below degree ten. For the section curve of the two cylinders above, a geometric cubic needs 57 pieces at 1e-7, the ordinary one 149, and degree 7 with inner points 7.1, without any equations to solve.

**Canal surfaces.** [Peternell and Pottmann 1997](https://doi.org/10.1006/jsco.1996.0087) prove that a canal surface with a rational spine and a rational radius has an exact rational parametrisation. The spine of a ball that rolls between two general surfaces is not rational, so a fit is needed in any case.

**Trims.** Two general bicubic patches meet in a curve of degree 324 ([Sederberg and others 2008](https://doi.org/10.1145/1360612.1360678)). So nobody stores exact trims. Heartwood keeps the two surfaces as the definition of the edge, and the question comes back only when a STEP file is written.

## The closest point, with a proof

Let X be the query point, d the distance to the best point so far, N(u, v) = |Xw − P|² with the patch P/w, and W = w². If all Bernstein coefficients of F = N − d²W are at least zero, no point of the piece is closer (standard hull). The coefficients approach the values as pieces are halved, so splitting ends on every piece where F > 0.

It does not end at the closest point itself, where F = 0. There a second argument is needed: F is convex around the point, and the point is a minimum. If a whole curve or region is equally close, as for a sphere seen from its centre, no finite splitting ends. Then some margin for rounding decides, and the size of that margin is the accuracy of the answer. So the margin has to stay at the size of the rounding for as long as the search makes progress, and the answer has to say which margin was used (ours).

## What STEP allows

The rules of ISO 10303-42, read in the [public schema](https://www.steptools.com/stds/stp_aim/html/schema.html):

- An inner knot has a multiplicity of at most p, and an end knot of at most p + 1. Knots rise strictly, and the counts have to add up (`constraints_param_b_spline`).
- All weights are positive (`curve_weights_positive`, and the same for surfaces).
- The degree has no limit.

So a jump and a negative weight are not legal in STEP, and a reader may refuse them.

## What the kernel builds on it

| Part | Rule it has to keep | Because of |
|---|---|---|
| Boxes of pieces, all trees of cells | Weights are positive. The box needs a few units of rounding, or its users add their tolerance | Hull |
| `BezierPatch::normal_cone` | A cone from the scaled hodograph when the weights are not a product, and from the steps when they are | Cones |
| `Free::faces_one_way`, extrusion of a free-form face | "Not decided" is an answer of its own and is not reported as "turns away" | Cones |
| The angle of a cone (`Spread`) | Measured by the chord, and padded by the rounding of a step, which grows with the distance from the origin | Small angles |
| `quotients`, `intersect/free/side.rs` | Bounds come from the ratios of coefficients of the exact numerator | Bounds for derivatives |
| `check_smooth` in `geom/free.rs`, creases in the STEP reader | A joint is judged at the joint itself, by the determinant and the second sign | Smooth joints |
| The margin around a free-form face | The strip does not fold, tested in every span or proved by a cone | Beyond the border |
| Knots | p + 1 inner knots that span less than about 2⁻⁴⁴ of the domain are a jump | Knots |
| `Search` in `geom/nurbs/project.rs` | The margin stays at the size of the rounding while the search makes progress, and is returned | Closest point |
| `basis.rs` | x and y = (b − t)/(b − a) are computed apart | Rounding |
| `interpolate` | Averages of the parameters as knots, and no exchange of rows | Solving for control points |
| `approximate` | Its tolerance is an aim and no promise, because it is compared at samples | Fits |
| Sweeps, rolling balls | Rows of degree 7 with four inner points | Number of pieces |

## Ideas beyond the literature

The search for each was short.

1. **Fit a surface along its normal only.** The fits above match points at fixed parameters. A canal surface only needs the distance to its spine to be right, and a point may slide along the surface. That leaves two free numbers for each control point and one condition. *To refute it:* take a patch of degree 2 by 5 between the crossed cylinders, hold its borders on both, and minimise the largest error along the normal. If it needs about as many pieces as the 23.8 of degree 5 above, the idea is wrong. The borders may use up the freedom.
2. **One certificate for "smooth, does not fold, leaves this direction".** The numerators of S_u and S_v are polynomials with known coefficients. So n·d > 0 for a direction d is one more test of Bernstein coefficients, of degree at most 3m − 2 by 3n − 2. Creases, folds and `faces_one_way` could share it. A cone throws away how S_u and S_v go together, and this test keeps it. *To refute it:* count the splits of both tests on the 88 parts of the benchmark. If the number does not fall by half, the dearer coefficients are not worth it.
3. **A closest point that stops early.** Most callers compare the distance with a tolerance and throw the point away. The search could stop as soon as its margin decides that. *To refute it:* count, over the random booleans, how many calls need only the comparison. Below 20 percent it is not worth it.
4. **Rows of degree 9.** They need 48 rows where degree 7 needs 59. *To refute it:* measure a cut with the faster basis. If degree 9 is not at least 10 percent faster, stay with degree 7.
5. **Powers around the middle, with a stored bound.** Keep them for each piece beside its Bézier net, with the error bound of that piece. Meshes and starting values would use the fast form, and proofs the net. *To refute it:* measure the share of evaluation in the time of a mesh. Below 30 percent it is not worth the memory.

## Sources

Read in full:

- C. de Boor, K. Höllig, M. Sabin, ["High accuracy geometric Hermite interpolation"](https://doi.org/10.1016/0167-8396(87)90002-1), 1987, read as report 692 of the University of Wisconsin
- R. Schaback, "Remarks on high accuracy geometric Hermite interpolation", from the author's page
- J. Kozak, ["On planar polynomial geometric interpolation"](https://arxiv.org/abs/2012.01049), 2022
- C. de Boor, ["The condition of the B-spline basis for polynomials"](https://ftp.cs.wisc.edu/Approx/bsplloccond.pdf), 1987
- P. Woźny, F. Chudy, ["Linear-time geometric algorithm for evaluating Bézier curves"](https://arxiv.org/abs/1803.06843), 2020
- The two rules of ISO 10303-42 named above, in the [public schema](https://www.steptools.com/stds/stp_aim/html/schema.html)

Read in part:

- D. Hermes, ["A curious case of curbed condition"](https://arxiv.org/abs/1806.05145) and ["Compensated de Casteljau algorithm in K times the working precision"](https://arxiv.org/abs/1808.10387)
- C. Fuda, A. Ramanantoanina, K. Hormann, ["A comprehensive comparison of algorithms for evaluating rational Bézier curves"](https://drna.padovauniversitypress.it/2024/3/9), 2024, 9 of 26 pages
- Mao Shi, ["Counterexamples to a conjecture on first derivative bounds of rational Bézier curves"](https://arxiv.org/abs/2510.17300)
- Zhong, ["An improvement on B-spline basis condition number"](https://arxiv.org/abs/2606.12270), and S. Foucart, ["Solutions to three spline-related conjectures"](https://arxiv.org/abs/2611.31314)
- C. de Boor, ["On the (bi)infinite case of Shadrin's theorem"](https://ftp.cs.wisc.edu/Approx/re_shadrin.pdf)
- A. Vavpetič, E. Žagar, ["On optimal polynomial geometric interpolation of circular arcs"](https://arxiv.org/abs/2003.06672)
- M. Peternell, H. Pottmann, ["Computing rational parametrizations of canal surfaces"](https://doi.org/10.1006/jsco.1996.0087), 1997, abstract and introduction
- F. Martin, U. Reif, ["Trimmed spline surfaces with accurate boundary control"](https://arxiv.org/abs/2009.02480), 2021, first page

Only the abstract was read, or the result is known from the papers above: Saito, Wang and Sederberg 1995, Sederberg and others 2008, Floater 1992, Nairn, Peters and Lutterkort 1999, Reif 2000, Filip, Magedson and Markot 1986, Shadrin 2001, Scherer and Shadrin 1999, Farouki and Goodman 1996, Mainar and Peña 1999, de Boor and Pinkus 1977, and Höllig and Koch 1996. The books of de Boor, Farin, and Piegl and Tiller were not at hand, so textbook facts carry a short proof here.
