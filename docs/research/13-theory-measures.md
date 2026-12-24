# The theory of volumes, inside tests and distances

Research note 13, December 2026. It covers the numbers that a kernel reads off a finished solid: volume, area, centroid and inertia, whether a point is inside, and how far two solids are apart. It also says what an independent audit can and cannot prove.

These numbers are what people check a part with, and the kernel judges its own results with them. A boolean trusts an inside test, and a random test trusts a volume. So each of them needs either a proof or an honest statement of what was only estimated.

A result with a paper beside it comes from that paper, and the list at the end says how much of it was read. "Ours" means worked out for Heartwood. "Standard" means textbook knowledge. TOL is 1e-7 mm.

## From a solid to its faces

Let w be the vector from a fixed point to a point of space, and f a homogeneous polynomial of degree k in w. Euler's relation w·grad f = k f gives div(f w) = (k + 3) f, and the divergence theorem gives

```
integral of f over the solid  =  1/(k + 3) · integral over the boundary of f (w·n) dA
```

The volume has the factor 1/3, the first moments have 1/4, and the second moments 1/5 (standard). The conditions are mild: finitely many smooth faces, an outward normal almost everywhere, and a closed boundary.

**What a volume cannot show (ours).** The formula also holds for a closed boundary that crosses itself. The left side then becomes the integral of f times the winding number. So a volume counts a part that two shells share twice, and gives no sign of it.

## From a face to its edges

On a face with the parameters u and v the integrand is g(u, v) du dv. Take F with ∂F/∂v = g. Stokes' theorem turns the integral over the face into the sum of −F du along its edges. Every plane, cylinder, cone, ball and torus has F in closed form.

The theorem is applied on the surface itself and not in a flat rectangle of parameters. So no seam is needed, as long as −F du is a smooth form on the closed face. That is the whole condition (ours):

| Surface | Where −F du is not smooth | What has to be added |
|---|---|---|
| Plane, cylinder | Nowhere. du is smooth on a whole cylinder | Nothing, also for loops that wind round |
| Cone | At the apex | F(apex) times the angle by which the boundary turns round the apex, or in it |
| Ball, with F = 0 at the south pole | At the north pole only | F(north) times a whole turn if the face holds the north pole |
| Torus | Nowhere, but F is not periodic | The mean of g over the whole torus times the area of the face in the parameter plane |

At the south pole of a ball the form does no harm, because F falls like the square of the distance from the pole and du grows like its inverse. So one pole that is clear of the edges is enough.

**The law of closed surfaces (ours, a simple case of de Rham's theorem).** On a ball, a torus or any other closed surface, the edges of a face determine an integral over it only up to a whole number of copies of the integral over the whole surface.

*Proof.* Let h be a form that is smooth on the whole surface. The integral of dh over the whole surface is zero, because there is no border. The area of the whole surface is not zero. So no smooth h has dh equal to the area, whatever the formula. A face and the same face with a full copy of the surface added have the same edges, and the edges cannot tell them apart. ∎

*What follows.* The number of copies has to come from somewhere else. Reading it from the size of the area is safe while the area is well away from zero and from the whole surface. A face that is nearly nothing and one that is nearly everything give the same number up to rounding, and no threshold can separate them. One question about one point does. A program that guesses gives a whole ball with a pin hole the volume zero.

**Patches.** [Gonzalez-Ochoa, McCammon and Peters 1998](https://doi.org/10.1145/285857.285858) show that every moment of a polynomial patch without trims is a finite sum of products of Bernstein coefficients. For a patch of degree p in v, the second moments have degree 5p − 1 in v, so Gauss's rule with ceil(5p/2) points is exact, and no smaller number is (ours: 2p from the two factors of f, p from w, p and p − 1 from the two derivatives). Two things are outside this:

- The **area** has a square root in it, so no number of points is exact. On a bicubic sheet with one steep wave, 8 points across left the area 1.1 percent off while the volume was exact.
- On a **rational** patch the zeros of the weight function decide. With weights 1, 30, 1 across, 12 points left the volume 1.9e-3 off.

So a sum across a patch needs an estimate of its own error in these two cases, just as the sum along an edge does. [Gunderman, Weiss and Evans 2021](https://arxiv.org/abs/2101.06497) use the same step to the edges for trimmed rational surfaces. They show fast convergence in tables and give no theorem with conditions.

## How many points an integral needs

**Gauss's rule** ([Trefethen 2008](https://people.maths.ox.ac.uk/trefethen/CC.pdf), Theorem 4.5, with n for the number of points). Suppose the function continues analytically into the ellipse with foci −1 and 1 whose half axes add up to ρ, and stays below M there. Then n points leave an error of at most

```
64 M / (15 (1 − ρ⁻²) ρ^(2n))
```

If it only has a k-th derivative of bounded variation V, the error is at most 32 V / (15 π k (2n − 1 − k)^k) for n ≥ k/2 + 1. The paper states both for n + 1 points, so its exponents look larger by two. *The first bound in short:* the Chebyshev coefficient of degree j is at most 2Mρ^(−j). The rule is exact below degree 2n, and it errs by at most 32/15 on each even Chebyshev polynomial from there on. The sum is a geometric series.

**Equal steps on a closed curve** ([Trefethen and Weideman 2014](https://people.maths.ox.ac.uk/trefethen/sirev56-3_385.pdf), Theorem 3.2). Suppose a function of period 2π continues analytically into the strip of half width a, and stays below M there. Then N equal steps leave an error of at most

```
4π M / (e^(aN) − 1)
```

So a trigonometric polynomial of degree d is integrated exactly as soon as N > d.

A closed edge has no ends, and the points that Gauss's rule crowds near the ends of each piece are wasted on it. So closed edges want equal steps.

*Example: a plane cuts a cylinder at a slant (ours).* In the angle u about the axis the edge has the height z = A + B cos u. The integrands of volume, area, first and second moments are z, z² or z³ times sines and cosines, of degree 4 at most. So **five** equal steps give all of them exactly, and four do not.

*Example: a hole of radius r goes straight through a rod of radius 1 (ours).* In the angle u about the hole the edge is at x = sqrt(1 − r² cos² u). The root vanishes where cos u = 1/r, so the strip has the half width a = arccosh(1/r). An error of 1e-15 needs about ln(1e15)/a steps:

| r | 0.1 | 0.3 | 0.5 | 0.9 | 0.99 |
|---|---|---|---|---|---|
| Steps by the strip | 12 | 19 | 27 | 74 | 244 |
| Steps measured | 10 | 14 to 16 | 20 to 22 | 54 to 60 | 160 to 189 |

The convergence is lost only where the two cylinders come to touch, as a goes to sqrt(2(1 − r)).

*What it is worth.* On a rod with such a hole, adaptive Gauss pieces of 10 points took 120 to 185 evaluations for each face of each edge, and 0.5 to 0.9 ms for the body. Equal steps on the four edges took 1.6 to 10 µs and agreed to 1.1e-14 (commit 564cf1c, laptop with a Core Ultra 7 155U under load, December 2026).

*Closed forms.* Circles and ellipses that a plane cuts from a round surface have them, because the integrand is a trigonometric polynomial. For two crossed cylinders the common volume needs complete elliptic integrals: 8R³/(3 sin β) · [(1 + k²)E(k) − (1 − k²)K(k)] with k = r/R and the angle β between the axes (Hubbell 1965, as [MathWorld](https://mathworld.wolfram.com/Cylinder-CylinderIntersection.html) quotes it). It gives 16R³/3 for equal cylinders at a right angle, and 2πr²R for a thin hole. Centroid, inertia and edges that are cut into parts would each need more formulas, and equal steps take the same few points for everything. So this is not worth it.

**Turning points (standard).** A closed edge that does not wind round the axis goes back and forth in u between m − h and m + h, and the height has a square root at both ends. The substitution u = m + h sin φ removes both roots, and the edge is a closed analytic curve in φ.

**Kinks (ours).** Where the m-th derivative of the integrand jumps, the error of the piece with the kink falls like the length of the piece to the power m + 1. To get from a jump in the second derivative to 1e-16 takes about 53/3, so 18 halvings. Cutting at the kink costs nothing. So an edge has to be cut wherever it crosses a knot line of its surface, and not only at its own knots.

### What an error estimate can prove

**From samples alone, nothing (standard).** For any finite set of places there is an analytic function that is zero at all of them and has any integral. A rule that looks at samples makes a guess about smoothness. [Aurentz and Trefethen](https://arxiv.org/abs/1512.01803) say so openly about their own rule.

A proof needs one more fact, and a kernel has two of them:

- **The places where the function stops being analytic.** Where a cylinder or cone meets another quadric, the height of the edge over the angle is a root of a quadratic equation, and its discriminant is a trigonometric polynomial of degree 2. The complex zeros of the discriminant and of the leading factor give the strip, and so the number of points before the first point. [Af Klinteberg, Sorgentone and Tornberg](https://arxiv.org/abs/2012.06870) use complex roots in the same way for integrals beside a wall, and find such estimates far better than those from high derivatives.
- **Bernstein coefficients.** They bound a polynomial everywhere, and not only at samples.

**Why narrow peaks seldom hide (ours, a reason and not a proof).** The integrands have their singular places at complex parameters. Near a pole of strength s at the distance d from the path, the function behaves like s d/(t² + d²). At the nearest sample, a distance h away, that is still about s d/h². With samples 0.1 apart, a peak of width 1e-6 adds 1e-4 s there. A bump without such a tail, like a Gaussian, could hide, and algebraic curves do not make one.

### A ball needs no poles (ours)

For a homogeneous f of degree k, a constant vector a, and a face on the unit sphere with its boundary counterclockwise as seen from outside:

```
(k + 2) · integral of f (a·n) dA  =  integral of (a·grad f) dA  −  integral along the boundary of f a·(dn × n)
```

*Proof.* Let T be f times the part of a that is tangent to the sphere. The tangent gradient of f is grad f − k f n, and the divergence of the tangent part of a is −2 a·n. So the divergence of T on the sphere is a·grad f − (k + 2) f (a·n). The divergence theorem on the sphere turns its integral into the flux of T across the boundary. There the outward direction times the element of length is dn × n, which is tangent, so the flux is the integral of f a·(dn × n). ∎

Used again and again, this brings every moment down to the area. The theorem of Gauss and Bonnet gives the area of a connected face: 2π(2 − loops), less height times angle for each arc of a circle, less the angles by which the boundary turns at its corners. No pole appears. On a ball with three caps cut off, four points on each circle gave the area and all moments up to degree 3 to 6e-15. The recurrence is known from the light of diffuse lamps ([Arvo 1995](https://doi.org/10.1145/218380.218467)). It was not found used for the masses of solids. The law of closed surfaces is still there: at a corner that turns by nearly half a turn, the angle flips from π to −π, and the area jumps by 2π.

## Solid angles and winding numbers

Seen from a point p, a face covers a solid angle, counted positive when p sees its inner side. The sum over a closed boundary divided by 4π is the winding number of p.

**Theorem (Gauss, standard).** Take faces in which every edge is used equally often each way. The winding number is a whole number at every point off the faces. It is constant on each connected piece of space that the faces leave free, and it changes by exactly 1 across a face.

*Idea of the proof.* The field r/|r|³ has no divergence away from p. So moving p without crossing a face changes nothing. Across a face the jump is the full 4π of a small sphere that the face cuts into two halves. Far away the number is zero.

Four consequences are easy to miss (ours):

1. **"A whole number" does not test the solid.** It follows from the edges alone, whatever the faces do. The distance to the nearest whole number tests that the edges close and that the integral has converged. The test of the solid is that the value is 0 or 1.
2. **0 and 1 everywhere means that no two faces cross.** Where two faces cross, the four sectors around the crossing have the numbers k, k + 1, k + 2 and k + 1. These cannot all be 0 or 1. The only faults left are contacts and double sheets with nothing between them.
3. **One point in each piece of free space is enough, and fewer are not.** For a boolean the pieces are those that the faces of both operands cut out together. Each piece has a part of a face on its border. So one point on each side of every part of the cut faces, thrown away parts included, sees every wrong choice.
4. **What no point can see** is a sheet of no thickness, and a fault in a piece that holds no point.

**The margin.** Suppose a value within 1e-3 of a whole number is accepted. A wrong acceptance needs an error of 0.999 in the integral, so that is safe. The other side: a hole in the boundary shows only if it covers more than 4π/1000 as seen from the point. For a round hole of diameter d that means a point within about 8d of it.

**From the solid angle to edges.** The field is the curl of a vector potential that is smooth except on a half line from p, the string. If the string misses the face, Stokes' theorem applies. If it leaves through the face, 4π is added. The crossing must not lie on an edge and must not be a tangent. [Spainhour and Weiss](https://arxiv.org/abs/2504.11435) use a full line along a fixed axis with a correction of one half for each crossing, under the same conditions. Along an edge the potential is (r × dr)·a / (|r| (|r| + r·a)). Its denominator is small only where the string passes close to the edge or the edge close to p. A string that points away from the surface rules out the first.

[Jacobson, Kavan and Sorkine-Hornung 2013](https://users.cs.utah.edu/~ladislav/jacobson13robust/jacobson13robust.pdf) show that the number falls off gently when a boundary has gaps. [Barill and others 2018](https://www.dgp.toronto.edu/projects/fast-winding-numbers/) replace far groups of triangles by a dipole and need a time that grows with the logarithm of their number.

**The inside test by a ray (standard).** If a ray from p crosses the boundary only inside faces, at a real angle, then the number of exits less the number of entries is the winding number. *Proof:* it is zero far away and changes by one at each crossing, with the sign of the crossing. ∎ Three conditions have to be checked: no hit within the tolerance of an edge, no hit at a grazing angle, and no hit lost. A lost hit changes the count by one. From outside that shows, because a sound body gives only 0 or 1. From inside it turns 1 into 0, and nothing shows.

**The chance of a bad direction (ours).** Seen from p, an edge at the distance d covers a band of width 2 TOL/d and length π at most on the unit sphere. So a random direction meets it with a chance of at most TOL/(2d). For 10,000 edges at the distance 1 that is 5e-4. With 24 directions, a failure of all of them does not happen by chance. It means that p is a few tolerances from an edge.

## The least distance

**Theorem (standard).** Let two bodies be apart. The least distance is reached, because both are closed and bounded. If it is reached inside a face, the line between the two points is square to that face. If it is reached inside an edge, the line is square to the edge. So it is among the common normals of six kinds of pairs from vertex, edge and face. The tip of a cone counts as a vertex, because it has no normal.

**Infinitely many common normals (ours, a sketch).** Along a connected family of common normals the distance is constant, because its derivative vanishes. A family on two analytic surfaces either leaves every bounded region or closes on itself. In the first case a member lies on the border of a face, and an edge or a vertex reports the same distance. In the second case one member is enough, if an edge is met on the way from it to a member inside both faces. The families are parallel planes, a plane and a cylinder along it, cylinders with parallel axes, balls with one centre, a ball on the axis of a round surface, tori with one axis, and cones with matching slopes.

**How many isolated ones.** [Lennerz and Schömer 2002](https://www.staff.uni-mainz.de/schoemer/publications/GMP02.pdf) bring the problem down to polynomials in one unknown. The degree is at most 24 for two quadrics, and at most 8 for planes, balls, cylinders and cones, and 8 cannot be lowered. So a kernel that finds all roots of a polynomial of degree 8 finds all of them.

**Free-form pairs need a bound.** [Johnson and Cohen 2005](https://users.cs.utah.edu/~dejohnso/GraphicsInterface2005_splinecones.pdf) compare lower bounds for pieces with the best distance so far. The answer is as certain as the bounds are. How many pieces are left depends on their quality (ours): near a least place where the gap grows like c x², a bound that is off by the size h of a piece keeps about 1/(ch) pieces of a face, and that grows without end. A bound that is off by h² keeps about 1/c. Where two surfaces run side by side c is zero, every such method keeps all pieces, and the case needs a formula. [Snyder and others 1993](https://www.microsoft.com/en-us/research/wp-content/uploads/2017/01/p321-snyder.pdf) use interval arithmetic with a test for a unique solution.

**A model is not a bound (ours).** The squared distance from a point to a bicubic patch has degree 6 in each parameter. A model of degree 5 through samples differs from it by a part that can vanish at any few test places and be large between them. Only a model of the full degree, or a bound on what was left out, makes the answer certain. For a rational patch, the squared distance times the square of the weight is a polynomial again.

## Boxes

A face reaches farthest in the direction a at a vertex, at a place of an edge where the tangent is square to a, or at a place inside where the normal is along a (standard). For planes, cylinders, cones, balls, tori, circles and ellipses these places have closed forms, so exact boxes cost nothing. A curve that is known at nodes needs a pad, and a proved pad is h²/8 times the largest second derivative between two nodes.

## What the kernel builds on it

| Part | Rule it has to keep | Because of |
|---|---|---|
| `part` in `mass.rs` | The body is closed, the factors are 1/3, 1/4 and 1/5 | Divergence theorem |
| `sphere_face`, `torus_face`, `free_face` | Near none or all of a closed surface the number of copies comes from a question about one point, never from a threshold | Law of closed surfaces |
| `ruled_face` | The apex adds its angle | Table of forms |
| `points_across`, `column` | ceil(5p/2) points for moments of a polynomial patch. Area and rational patches need an estimate across the patch, and it goes into the error that is returned | Patches |
| `integrate_edge`, `refine` | Edges are cut where they cross a knot line of the surface. An estimate from samples is called an estimate | Kinks, error estimates |
| `Mass.error` | Counts every sum that can be off, in both directions of a patch | Error estimates |
| `whole`, `winding` in `audit.rs` | 0 or 1 is the test of a body, and "a whole number" is the test of the integral | Consequence 1 |
| `audit_boolean`, `audit_body` | A point that is dropped is replaced, and faces without a point are reported. The room around a point is measured from faces and not from their endless surfaces | Consequences 3 and 4 |
| `by_ray` in `query.rs`, `Cells::side` | A count other than 0 or 1 means that a hit was lost or doubled, and is no answer | Ray test |
| `relate/critical.rs` | All roots of polynomials of degree up to 8 are found with a proof. A family needs one member | Least distance |
| `settle` in `relate/smooth.rs` | The lower bound comes from a model of full degree or a bound on the rest | A model is not a bound |
| `Curve::project` for section curves | Every chord that could hold the closest point is tried, not only the nearest | Boxes: the arc may be up to its height nearer than its chord |
| The box of a section curve | Its pad comes from a second derivative | Boxes |

The audit is independent of the solver only where it shares no code with it. For free-form faces the string of a solid angle needs the crossing of a line with the face, and that comes from the same function as the ray test.

## Ideas beyond the literature

1. **The number of points before the first point.** The discriminant of the height is a trigonometric polynomial of degree 2, so its zeros are the four roots of one quartic in e^(iu), which has a formula. They give the strip, and the strip gives N. A mass could carry a proved error without any trial. *Tried in Python* on a cylinder of radius 1 against random cylinders, cones and balls: with N = ln(1e13)/a, 60 of 2,351 rings were off by more than 1e-13. With N = 4 + ln(1e13)/a, none of 1,448 was, and the largest error was 4.5e-15. The median was 53 points. The 4 stands for the degree of the sines and powers in the moments. A proof needs the size M in the strip in its place. *To refute it:* run it in the kernel for all pairs of quadrics and for arcs.
2. **Masses of faces on balls without poles,** by the recurrence above. A ball with 100 caps cut off should take less time than one evaluation of a section curve for each cap. *To refute it:* a face with a corner as sharp as 1e-8, where the angle in the theorem of Gauss and Bonnet flips.
3. **An audit that leaves no piece out.** The boolean knows the list of all parts of the cut faces and can hand it to the audit. By consequence 3 the audit then proves that each part was kept or dropped rightly. It does not prove that no intersection curve was missed, because then the list is too short. *To refute it:* flip the choice for one part at a time in the random booleans. The audit must find all of them.
4. **A tree of vector areas for curved faces.** The flux of a far face is close to its vector area times the field at its centre, and the vector area is an integral along edges. A tree over the faces with these sums would give a winding number in logarithmic time for curved faces too. *To refute it:* compare the tree with the exact sum at 10,000 points of a plate with 1,024 holes. The difference must stay below 1e-4.
5. **Points that belong to the edge.** Mass, closure, winding and mesh walk the same edges, each with its own points. If the edge keeps the N points of idea 1, a far winding number needs no evaluation of a curve. *To refute it:* count the pairs of a point and an edge in the audits of the 88 parts that are far enough. Below half, it is not worth the memory.
6. **A free second opinion.** The share of random points that an audit finds inside, times the volume of the box, must agree with the volume to within five standard deviations. That is rough, and it catches every volume that is off by a whole copy of a surface.

## Sources

Read in full or in the theorems used here:

- L. Trefethen, ["Is Gauss quadrature better than Clenshaw-Curtis?"](https://people.maths.ox.ac.uk/trefethen/CC.pdf), SIAM Review 50, 2008
- D. Gunderman, K. Weiss, J. Evans, ["High-accuracy mesh-free quadrature for trimmed parametric surfaces and volumes"](https://arxiv.org/abs/2101.06497), 2021
- J. Spainhour, K. Weiss, ["Robust containment queries over collections of trimmed NURBS surfaces via generalized winding numbers"](https://arxiv.org/abs/2504.11435), 2025
- A. Krishnamurthy, S. McMains, ["Accurate moment computation using the GPU"](https://mcmains.me.berkeley.edu/pubs/SPM2010KrishnamurthyMcMains.pdf), 2010. Their bound takes the distance of each patch from its triangles as given.
- C. Lennerz, E. Schömer, ["Efficient distance computation for quadratic curves and surfaces"](https://www.staff.uni-mainz.de/schoemer/publications/GMP02.pdf), 2002
- D. Johnson, E. Cohen, "Bound coherence for minimum distance computations", 1999, and ["Distance extrema for spline models using tangent cones"](https://users.cs.utah.edu/~dejohnso/GraphicsInterface2005_splinecones.pdf), 2005
- J. Snyder and others, ["Interval methods for multi-point collisions between time-dependent curved surfaces"](https://www.microsoft.com/en-us/research/wp-content/uploads/2017/01/p321-snyder.pdf), 1993

Read in part:

- L. Trefethen, J. Weideman, ["The exponentially convergent trapezoidal rule"](https://people.maths.ox.ac.uk/trefethen/sirev56-3_385.pdf), SIAM Review 56, 2014, first 20 pages
- C. Gonzalez-Ochoa, S. McCammon, J. Peters, ["Computing moments of objects enclosed by piecewise polynomial surfaces"](https://doi.org/10.1145/285857.285858), 1998, 10 of 15 pages
- J. Binysh, G. Alexander, ["Maxwell's theory of solid angle and the construction of knotted fields"](https://arxiv.org/abs/1805.10358), 2018
- G. Barill and others, ["Fast winding numbers for soups and clouds"](https://www.dgp.toronto.edu/projects/fast-winding-numbers/), 2018
- L. af Klinteberg, C. Sorgentone, A. Tornberg, ["Quadrature error estimates for layer potentials evaluated near curved surfaces in three dimensions"](https://arxiv.org/abs/2012.06870), 2020
- Excerpts of J. Aurentz and L. Trefethen, ["Chopping a Chebyshev series"](https://arxiv.org/abs/1512.01803), 2015, of A. Jacobson, L. Kavan and O. Sorkine-Hornung, ["Robust inside-outside segmentation using generalized winding numbers"](https://users.cs.utah.edu/~ladislav/jacobson13robust/jacobson13robust.pdf), 2013, and of J. Arvo, ["Applications of irradiance tensors to the simulation of non-Lambertian phenomena"](https://doi.org/10.1145/218380.218467), 1995

Only the abstracts of Y. Lee and A. Requicha, "Algorithms for computing the volume and other integral properties of solids", parts [I](https://doi.org/10.1145/358628.358643) and [II](https://doi.org/10.1145/358628.358648), 1982, were read, and nothing here rests on them.

US patent 9,030,473, "distance between two curved surfaces", works on meshes. Google Patents lists it as expired because of unpaid fees. The search for patents was not systematic.
