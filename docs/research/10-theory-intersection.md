# The theory of intersection

Research note 10, December 2026. It says what can be proved about the curves in which two surfaces meet. [Note 03](03-intersection.md) has the formulas and the methods.

A boolean is only as good as its section curves. A lost loop gives a solid with a hole in its boundary, and a branch that jumps to its neighbour gives a solid with the wrong shape. Neither shows in the numbers of a single point, because every point of a wrong curve can lie on both surfaces. So the claim "these are all the branches, and each one is followed to its own end" needs a proof.

A result with a paper beside it comes from that paper, and the list at the end says how much of it was read. "Ours" means worked out for Heartwood. "Standard" means textbook knowledge. Lengths are in millimetres, and the tolerance is 1e-7.

## Crossing and touching

Take a face of surface A, and let f be the signed distance of its points from surface B. The intersection is the set f = 0 on A.

Where the normals of A and B differ, the gradient of f on A is not zero. By the implicit function theorem the set is a smooth curve there. The surfaces **cross**. Where the normals are parallel the gradient is zero, and the surfaces **touch**. Everything difficult happens at touching points.

Sard's theorem says that almost every small shift of B removes all touching points. It does not say how far from touching the shifted surfaces are. So a shift lets an algorithm end with probability one, and it gives no bound on the time.

## No branch is lost, away from touching points

Papers have several tests that exclude a closed loop:

- [Sederberg and Meyers 1988](https://doi.org/10.1016/0167-8396(88)90029-5): there is no closed loop if the normals of both patches fit into cones that can be separated.
- [Hohmeyer 1991](https://doi.org/10.1142/S021819599100030X), Theorem 1: suppose one plane through the origin separates the normals of A from those of B, and another separates the normals of A from the negatives of those of B. Then the intersection has no loop and no singular point inside, and it runs one way along the cross product of the two plane normals. This version needs no assumption on the shape of the parameter domain.
- [Zundel and Sederberg 1996](https://scholarsarchive.byu.edu/facpub/1150): a series of cheaper and dearer tests of this kind.

Heartwood uses a sharper test on each pair of cells, and it needs its own proof.

*Setting.* A cell of the patch x(s, t) has a middle derivative w in the direction s. The true derivative differs from w by a vector of length at most `turn`, whose part along the middle normal n_x is at most `turn_n`. A cell of the patch y(u, v) has a middle normal n_y. Take the cross product of a value of y_u and a value of y_v, **taken at any two points of the cell**, and scale it to 1 along n_y. It differs from n_y by at most `tilt`. Let c = |n_x · n_y| and q = sqrt(1 − c²). Let `lean` be a bound on |w · e| for every such difference e.

**Theorem 1 (ours).** If

```
|w · n_y|  >  turn_n · c + turn · q + lean + turn · tilt
```

then every curve t = const of the first cell meets the second cell at most once, and it crosses there.

*Proof.* Suppose x(s₁, t) and x(s₂, t) both lie on the second cell. Their difference divided by s₂ − s₁ is the mean of the derivative along the way, so it is w + d with |d| ≤ turn and |d · n_x| ≤ turn_n. Both points lie on y. Go from one parameter to the other on a straight line. The difference of the points is then a combination of the mean of y_u and the mean of y_v along that line. It is perpendicular to the cross product of these two means. That product, scaled, is n_y + e with |e| ≤ tilt. So 0 = (w + d) · (n_y + e). The first term is w · n_y. The second, d · n_y, is at most turn_n · c + turn · q. The third is at most `lean`, and the last at most turn · tilt. The first is larger than the sum of the others, so this is a contradiction. If s₂ goes to s₁, the same bound says that the derivative is not tangent to y, so the curve crosses. ∎

The words in bold are a condition that is easy to miss. The two means are averages of different functions, so a bound on the normals of y alone, both derivatives at one point, is not enough. A bound made from separate ranges for y_u and y_v covers it.

*What follows.* In such a pair of cells the intersection is a graph over t. No loop fits in, every arc ends on a side of a cell, and the ends sorted by t belong together as first with second and third with fourth.

**Theorem 2, a whole search (ours).** Assume that every point on the sides of cells is found, that the bounds on the derivatives also hold with rounding, and that the search ends with each pair of cells either proved empty or settled by Theorem 1. Then the curves are all components of the intersection of the shifted surfaces, each with the right ends.

*Proof.* The pairs of cells cover all pairs of points. Theorem 1 gives the arcs in settled pairs, and arcs of neighbouring pairs share their end points. ∎

**Down to which size.** Let d be the length of the shift. A component of the original intersection is still there after the shift if the strip |f| ≤ d around it has f = d on one side and f = −d on the other. This is the strip rule further down. The shift is at most 5.3e-9 for models up to 6e4 mm. So the proof covers every loop that goes deeper than 5.3e-9. On a surface of radius 100 such a loop is 2 µm across.

**Cost.** The right side of Theorem 1 shrinks with the size of the cell and the left side stays. So a pair settles once the cell is below a constant times the sine of the angle divided by the curvature. The depth of the search grows with the logarithm of the angle. At a touching point the search never ends, and this is so for every test of this kind.

**Roots on the sides.** A side of a cell against the other cell is a system of three equations with a unique root wherever a contraction factor is proved to be at most 0.2. Roots that cannot be separated lead to another shift. A series that is cut off needs a bound on what was left out, or this step is not proved.

## At a touching point

The kind of contact depends on f alone, up to a change of coordinates and a factor that is not zero ([Montaldi 1986](https://doi.org/10.1307/mmj/1029003348), theorem on contact). So it is enough to study one function of two variables. Let H be the matrix of its second derivatives.

**Morse lemma (standard).** Where H is regular, f looks like ±s² ± t² in suitable coordinates. With f = 0 at the point, the set is one point if det H > 0 and two crossing curves if det H < 0.

**Splitting lemma (standard).** Where H has rank 1, f looks like ±s² + r(t), and r starts at order 3 or higher. The rest r decides everything. For f = s² + r(t):

| r(t) | The set f = 0 | Example |
|---|---|---|
| t³ | Cusp | A cylinder in a ring, just thick enough that one difference of curvatures vanishes |
| t⁴ | One point | |
| −t⁴ | Two curves that touch, a tacnode | A cylinder of radius 0.5 along y through (2, ·, 0.2), in a ring with radii 2 and 0.7 |
| 0 | A curve of contact | A ball in a tube, a plane on a cylinder |

The tacnode by hand (ours): the surfaces touch in (2, 0, 0.7), and y runs along the ring there. With k = sqrt(1.4), the branches are x − 2 = y²/(4(k − 1)) and x − 2 = −y²/(4(k + 1)), up to higher powers of y.

So second derivatives alone do not classify a contact with det H = 0. The [Hyperbook, section 6.4](https://web.mit.edu/hyperbook/Patrikalakis-Maekawa-Cho/node122.html), after [Ye and Maekawa 1999](https://doi.org/10.1016/S0167-8396(99)00018-7), calls this case a "tangential intersection curve". The first three rows show that this is too strong.

### When may a box around a contact be cut out?

A common method cuts a box out around the touching point and joins the branches that cross its border. This is right only if the box holds nothing else, and a count at the border does not show that. [Burr, Choi, Galehouse and Yap](https://arxiv.org/abs/1102.5463), Lemma 15, prove such a count for boxes below a separation bound, which exists for polynomials with integer coefficients. Without one, bounds on H are needed.

**Theorem 3 (ours).** Let the box be convex.

- (a) If H is definite everywhere in it, there is at most one critical point. The set f = 0 is empty, one point, one closed curve, or arcs that end on the border.
- (b) Suppose there is a fixed direction e with e·He > 0 everywhere, and a fixed direction g with g·Hg < 0 everywhere. Then there is no loop, and there is at most one critical point. If f = 0 there and the set meets the border in 4 points, the set is exactly one crossing.

*Proof.* The difference of the gradients at p and q is the mean of H along the way, applied to p − q. In (a) the mean is definite. In (b) it is positive along e and negative along g, so its determinant is negative. In both cases it is regular, so two points cannot both have gradient zero. In (a) f or −f is convex, so the set is the border of a convex region. In (b) a loop would enclose a largest or smallest value of f, and there H would be semidefinite. Four arms leave a crossing, and as there are no loops, each of them reaches the border. They use up the four points, so nothing else is in the box. ∎

**"H is indefinite everywhere" is not enough for (b) (ours).** Take f = eˣ cos y − x − 1. Its determinant is −e²ˣ, negative everywhere. It has critical points at (0, 0) and at (0, 2π), and f = 0 at both. A box around both looks like a saddle at every point, and it holds two crossings. The directions e and g have to stay fixed over the box. Bounds on each entry of H around its value in the middle give this. Samples do not, and the sign of det H at every point does not either.

**Theorem 4, the valley (ours).** Let f_ss > 0 on the box |s| ≤ S, |t| ≤ T, and f > 0 on the sides s = ±S. Let r(t) be the smallest value of f(s, t) over s. Then:

- the line at t holds two points of the set, one or none, as r(t) is negative, zero or positive;
- over each connected part of {r ≤ 0} the set consists of two graphs over t, and they meet exactly where r = 0;
- if f changes by at most ε everywhere, r changes by at most ε.

*Proof.* On each line f is strictly convex and positive at both ends. That gives the first statement. Where r < 0 the two roots are simple, so they depend smoothly on t, and where r goes to 0 they come together at the lowest point of the line. The smallest value of a function moves by no more than the function does. ∎

This turns **every** contact with H of rank 1, of any order, into a question about one function of one variable: cusps, tacnodes, curves of contact, and near misses of all of them. A tacnode is a part of {r ≤ 0} with r = 0 at one inner place. Contacts of rank 0, where all curvatures agree, stay outside. Among planes, cylinders, cones, balls and tori they are known only on pipe elbows and S bends.

## Following a branch without a jump

A step along a curve is certified when one can prove that the new point lies on the branch of the old one. Four ways are known:

- [Hauenstein and Sottile](https://arxiv.org/abs/1011.1091), after Smale: a number α is computed from all derivatives at the point. If α < 0.157671 Newton converges, and the root is within 2β.
- [Guillemot and Lairez](https://arxiv.org/abs/2401.17973): a box that is proved to hold exactly one root, by Krawczyk's test, moves along the curve. In their tests this took 2 to 3 times as long as tracking without a proof.
- [Lee](https://arxiv.org/abs/2512.01355), Theorem 2: a formula for a safe step, from bounds on the derivatives.
- Cells in which the curve is a graph. A point is the only root on a line inside a settled cell, so no jump is possible. It costs nothing extra where the cells exist already.

After the search the cells are gone, and a stored curve is evaluated with Newton from a cubic. For that there is a cheap test.

**The test of a start (ours, from the theorem of Newton and Kantorovich).** A point p of the curve is wanted on both surfaces and in a plane across the curve with the unit normal x, where x is along the cross product of the two surface normals at the start. The start lies in this plane, at the distances a and b from the surfaces. Let c be the cosine between the two normals at the start. Let κ₁ and κ₂ bound the second derivatives of the two signed distances in the ball of radius ρ about the start, and let K = sqrt(κ₁² + κ₂²) with ρ ≥ sqrt(1 − |c|)/K. If

```
sqrt(a² + b²)  ≤  (1 − |c|) / (2K)
```

Newton converges to a root, and there is no other root within sqrt(1 − |c|)/K of the start. A second derivative of the signed distance is a curvature of the surface, a little larger at a distance from it.

*Proof.* The rows of the derivative J are the two normals and x. The first two span a plane, in which the smallest singular value is sqrt(1 − |c|), and x adds the value 1. So |J⁻¹| = 1/sqrt(1 − |c|). J changes by at most K per unit of length. The theorem asks for |J⁻¹|² K sqrt(a² + b²) ≤ 1/2. ∎

If this holds for every parameter between two nodes, the solutions form one continuous curve from one node to the other, so the curve is on its branch everywhere.

*Where it fails.* A plane cuts a crescent of the depth δ off a ring with tube radius r. Its half width is w = sqrt(2rδ), and at the curve 1 − |c| is about w²/(2r²) = δ/r. The test then asks for a start that is off by less than about δ/2. In the middle of the crescent the normals are parallel, and a cubic whose guess falls there is off by about δ. So on a thin crescent the nodes have to be close enough for the cubic to stay on its side, and an evaluation that did not reach the surfaces has to say so. On a ring of 1000/1 with a crescent 1e-5 deep, an evaluation without this check returned points 1e-5 off, a hundred tolerances.

### A point fixed by a guide

A section curve stores two surfaces and a guide h(t). The point is on both surfaces and in the plane (p − h)·h′ = 0. Three facts (ours):

- The point is fixed as long as the determinant of n_a, n_b and h′ is not zero. So the surfaces have to cross, and the guide must not run across the curve.
- The speed along the curve is (|h′|² − (p − h)·h″) / (x·h′), with x the unit direction of the curve. *Proof:* differentiate the plane equation and put p′ = speed · x. ∎ So the parametrisation is regular as long as p is nearer to the guide than the radius of curvature of the guide. A cubic between nodes that are θ of turning apart is off by about θ⁴/384 of the radius. For θ = 0.3 that is 2e-5, so there is room.
- Near a crossing point of two branches, with principal differences of curvature λ₁ and λ₂, the sine of the angle at the distance s is about sqrt(|λ₁λ₂|) s. The error of a point grows like the rounding divided by this. With a rounding of 1e-15 and curvatures of 1, a point 1e-6 from the crossing is known to 1e-9. At a cusp s² = t³ the angle falls like the distance to the power 3/2, and between the branches of a tacnode like its square.

At the apex of a cone there is no normal, so none of this holds. The curve leaves the apex along a ruling, and that direction has to come from outside.

## Two quadrics

**Classification.** Two quadrics A and B span the family A + λB. The roots of det(A + λB) and the ranks at them give the type. For families that are not singular, [Tu, Wang, Mourrain and Wang](https://arxiv.org/abs/cs/0701121) list 35 types of different shape. [Dupont, Lazard, Lazard and Petitjean, part II](https://doi.org/10.1016/j.jsc.2007.10.012) list all families, the singular ones too.

**Which of the 35 can balls, cylinders and cones make? (ours, not proved complete)** A cylinder or a cone is a member of the family with rank 3 at a real root, and two of them need two such roots. By our count 17 of the 35 remain: 1, 2, 3, 5, 6, 7, 9, 11, 13, 14, 15, 16, 17, 19, 20, 24 and 25. Type 15 needs both halves of a double cone, so with half cones it looks like type 7. Three singular families come on top: a common apex, parallel cylinders, and two surfaces that touch along a ruling.

| Type | The set | Made by |
|---|---|---|
| 1 | Two ovals | cylinder or ball or cone with cylinder or cone |
| 2, 16 | Nothing | |
| 3 | One oval | the same pairs as type 1 |
| 5 | Figure eight | cylinders, ball and cylinder. The node can be the apex of a cone |
| 6 | An oval and a point | cylinder and cone, ball and cone |
| 7, 25 | One point | touching from outside |
| 9 | A line and a cubic | two surfaces with a common ruling that cross there |
| 11 | Cusp | cylinder and cone, ball and cone |
| 13 | Two conics that cross in 2 points | a common inscribed ball |
| 14 | Two conics apart | cylinder and cone, ball and cylinder, cones |
| 17 | One circle | ball in a cylinder, two balls |
| 19, 20 | Contact along a circle, nothing | ball in a tube, balls with one centre |
| 24 | A circle and a point | ball and cone |
| singular | A conic and a double line | touching along a ruling |
| singular | 0 or 2 rulings | half cones with one apex |
| singular | 2 lines, or contact along one | parallel cylinders |

This table is the list of inputs that every solver for these pairs should be tested with, in several positions and with both orders.

**Where the papers disagree.** Tu and others say that det(A + λB) vanishes for all λ "if and only if A and B are two singular quadrics sharing a singular point". Dupont and others list a family without a common singular point: a conic and a double line. The second is right (ours). Take a cylinder and a cone that touch along a ruling. All members of the family touch the same plane along that line. A regular quadric touches a plane in one point at most, so no member is regular, although the cylinder and the cone have different singular points. We also checked such a pair with numbers. A program built on the first statement would take this pair for a common apex.

**A common ruling (ours).** Along a ruling a cone or cylinder has one tangent plane. If the planes of the two surfaces along a common ruling differ, the surfaces cross at every point of it except at an apex. So the other part of the intersection can meet the line only at an apex, or at infinity on a cylinder.

### A closed formula when an apex lies on the other surface (ours)

Let P be the apex of a cone and w(u) the unit direction of its ruling at the angle u. On the point P + v w(u) the other quadric reads a v² + 2 b v + c. If P is on that quadric, c = 0 for all u, and

```
v(u) = -2 b(u) / a(u)
```

There is one point per ruling, no square root and no branch point. As trigonometric polynomials a has degree 2 and b has degree 1. Their zeros hold the whole classification:

- A zero of b is a passage through the apex, and the direction there is the ruling w(u).
- A zero of a is an end at infinity.
- A common zero is a common ruling. For different apexes there is at most one, the line through both apexes or the direction of the cylinder. So its angle comes from geometry and needs no search for roots. If the surfaces cross along it, divide a and b by it once and add the ruling as a line. If they touch along it, divide twice and add nothing.
- If the other surface is a cone with the same apex, b is zero everywhere, and the zeros of a are the common rulings. Two half cones have at most 2.

*Proof of "once or twice".* Let u₀ be the angle of the common ruling. The gradient of the quadric at P + v w(u₀) is linear in v, and it is square to the ruling. The surfaces touch along the ruling if and only if the gradient is also square to w′(u₀) for all v. The part without v says b′(u₀) = 0, and the part with v says a′(u₀) = 0. ∎

With τ = tan(u/2), the point v(u) w(u) is a quotient of two polynomials of degree 4 in τ. After one division the degree is 3, after two it is 2. These are the nodal quartic, the cubic and the conic of the tables. So these curves are exact NURBS curves. A prototype was right on 16 kinds of input in 8 random positions each, with no point farther than 4e-14 from the surfaces. The apex was exactly on the other surface in all of them.

## Sections of a torus

**A plane (ours).** Let β be the angle between the normal of the plane and the axis, s = R sin β, and k the distance of the plane from the centre. The plane touches the torus exactly when |k| = s + r or |k| = |s − r|. *Proof.* The torus consists of all points at the distance r from the centre circle. A plane touches it when it is the tangent plane at a point p + r n, where p is on the circle and n, the plane's normal up to sign, is square to the circle at p. The two points p of the circle whose tangent is square to n have the heights ±s along n. ∎

So the type changes only at these distances. There are ten types: contact from outside, one oval, a figure eight with its loops side by side, two ovals side by side, a figure eight with one loop inside the other, two nested ovals, the two Villarceau circles at s = r and k = 0, contact along a circle, two circles through the axis, and two circles across it.

**How many ovals there can be (ours, from Harnack's theorem).** A curve that does not fall apart into simpler ones has at most genus + 1 ovals.

| Pair | Largest number of ovals |
|---|---|
| Two quadrics | 2 |
| Torus with a plane or a ball | 2 |
| Torus with any other quadric | 6 |

The genus is 1 for two quadrics. For a plane or a ball with a torus it is at most 1, because the torus counts twice along a circle at infinity. For another quadric with a torus it is at most 5. A count above these numbers proves a mistake.

## What "meeting by more than the tolerance" means

[Cohen-Steiner, Edelsbrunner and Harer](https://doi.org/10.1007/s00454-006-1276-5) prove that the persistence diagram of f moves by at most ε when f does. The critical points themselves are not stable. A flat valley can break up into any number of tiny touches under a change of 1e-15. So a rule that counts critical points cannot be stable.

[Edelsbrunner, Morozov and Patel](https://arxiv.org/abs/0911.2142) and [Bendich, Edelsbrunner, Morozov and Patel](https://arxiv.org/abs/1102.3389) ask the question that a kernel has to ask: which features of f = 0 are there for **every** function within r of f? Take the strip |f| ≤ r. What survives is what both of its borders, f = r and f = −r, can reach, and the number of survivors only falls as r grows.

That gives the strip rule of [decision 10](../plan.md#decisions) (ours, from their theorem):

> Take the strip where the surfaces are within the tolerance of each other. A connected part of it is a crossing if it borders on both sides, a contact if it borders on one side, and a shared surface if it has no border.

*Proof.* If a part borders on both sides, there is a path in it with f = r at one end and f = −r at the other. Every function within r of f is ≥ 0 at the first end and ≤ 0 at the second, so it has a zero on the way. If it borders only on f = r, then f + r ≥ 0 on the whole part, and this function within r of f never changes sign. ∎

Three remarks:

- For a dip, the strip rule and the rule "a critical value within the tolerance" agree. For a saddle within the tolerance neither "joined" nor "apart" survives every change, so a node is one of three right answers. When several touches lie close together, only the strip rule judges them as one.
- No definition removes the jump. A yes or no has to change somewhere. The theorem only says that it changes where the depth equals the tolerance, up to the error of the depth, and nowhere else.
- Exact methods for quadrics need rational input. With doubles every special type turns into a general one nearby, at depths of 1e-16. A kernel has to decide with a tolerance, and none of those papers says how.

## Curves against surfaces

Along a curve the signed distance to a surface is a function g(t) of one variable. The search finds the turning points of g and walks from one to the next. A sign counts only when it is beyond the tolerance.

**Theorem 5 (ours).** Suppose all turning points of g are known. Then the walk reports a change of side exactly where every function within the tolerance of g has one.

*Proof.* Between a value above the tolerance and the next one below minus the tolerance, every such function changes sign. On a stretch without such a change, g + tol or g − tol has no change of sign, and it is within the tolerance of g. ∎

So the multiplicity of a root matters only as odd or even. Odd is a change of side and even is a touch. The kernel never has to decide whether a root is double.

*A condition that is not met to the letter.* The turning points come from the implicit equation F and not from the distance g. Write F = g·G with G > 0. At a turning point of F, g differs from its own nearest extreme value by about (g G′/G)² / (2 g″). Where g is as small as the tolerance, this is of the size of its square, so it changes no answer (ours). It fails only where G goes to zero, at an apex and where a torus crosses its axis.

*Evidence.* 5,600 lines and circles that meet a torus, a cylinder or a cone to the orders 2, 3 and 4, and near an apex, moved off by 1e-10 to 1e-1, at sizes 1 and 100. There was no wrong answer against a grid of 8,000 places per curve (commit 1485d75, December 2026). The grid uses the same distance function, so this tests the search and not the distance.

Two curves in space have no such rule, because neither has two sides. A kernel should meet edges with surfaces instead.

## Rounding

A proof from bounds needs bounds that hold in floating point. Halving a net of degree p once adds at most p rounding errors of 1.1e-16 times the largest coordinate `far`. After h halvings in a direction the error is at most about 1.1e-16 · far · p · h. For degree 3 and 30 halvings that is 1e-14 · far.

Measured, December 2026: after 12 halvings the error was at most 1.1e-15 · far for the degrees 2, 3 and 5, and 1.4e-15 · far for degree 9. Weights from 1 down to 1e-4 made no difference. So the true error is far below the bound, but a fixed constant below the bound is no proof.

## What the kernel builds on it

| Part | Rule it has to keep | Because of |
|---|---|---|
| `judge_patches`, `judge_smooth` in `intersect/free/cells.rs` | A pair of cells is settled only by the inequality of Theorem 1, with `tilt` over derivatives from different points | Theorem 1 |
| `side_by_side`, `one_way` | The same to second order, with a bound on the third | Theorem 1 |
| `intersect/free/roots.rs` | Every root on a side is found or the shift is given up. A series needs a bound on its rest | Theorem 2 |
| `intersect/free/contact.rs`, `add_zone` in `intersect/net.rs` | A zone is cut out only when H is proved to keep its form over the whole zone with fixed directions. A wrong count at the border is a refusal | Theorem 3 |
| `graze`, and every other rule for contacts | The strip rule over connected parts, not a critical value alone | Strip rule |
| `Rulings`, `ruled` in `intersect/surfaces.rs` | A cone whose apex lies on the other surface is swept with v = −2b/a. A ruling that lies on the other surface as a whole becomes a line of its own | Closed formula |
| `stretches` in `intersect/branches.rs` | "Within the tolerance all the way round" means contact only if no ruling lies on the other surface as a whole | Closed formula, a = b = c = 0 |
| `SectionCurve::new` | The direction in an apex is a ruling and is handed in, because the cross product of the normals does not exist there | Guide |
| `slide` in `geom/section.rs` | A point is returned only when it lies on both surfaces up to the rounding, and otherwise the caller is told | Test of a start |
| `place` | Nodes are close enough that the test of a start holds between them | Test of a start |
| `zeros`, `turning_points_of` in `math/poly.rs` | The list of turning points is complete. A model that was only compared with samples gives no proof | Theorem 5 |
| `intersect/pierce.rs` | The cone of tangents of a piece comes from a bound, not from samples | Theorem 1 for one curve |
| Noise of nets, free or not | Grows with the degree and the number of halvings | Rounding |

## Ideas beyond the literature

None of these was found built.

1. **The valley as the only code for contacts.** Theorem 4 covers simple contacts too, because they also have a direction with a second derivative that is not zero. One routine could replace zones, their samples and their counts, and follow a long stretch of near contact in one strip. The function r is as stable as f, and critical points are not. A prototype for a torus and a cylinder proved f_ss > 0 with 34 boxes for the tacnode and with 9 and 1 for two cusps. It found the right number of arms in each case, also after moves of 1e-10 to 1e-4. *To refute it:* take two free-form sheets that touch along a wavy curve with a gap of 0.5 to 2 tolerances. If the proof needs more than about a hundred boxes for a strip, zones are better.
2. **Contacts from two ordinary solves.** The set f = ±tol on A is the intersection of A with an offset of B. For planes, cylinders, cones, balls and tori the offset is of the same kind. So the borders of the strip are regular intersections, which the solver finds already, and the strip rule needs no code for contacts. Its first use would be as a judge in random tests. *To refute it:* run the table of types with moves of 1e-9 to 1e-6 and compare the number of parts. If the offsets themselves touch at common sizes, it needs a second value close to the tolerance.
3. **Exact rational curves for all singular pairs of quadrics.** The formula for an apex gives NURBS curves of degree 4, 3 or 2. A curve with a node on two cylinders is rational as well, seen from its node. A special position would then give a better curve than a general one: exact ends, no Newton, and an exact export to STEP. *To refute it:* build the nodal curve of cylinders with radii 1 and 0.6, move one cylinder by 1e-8, and measure how far the curve is off near the node. If that is above the tolerance, only the cases with an apex are worth it.
4. **A certificate for each section curve.** Between two nodes, the implicit equation of an exact surface along the cubic is a polynomial of degree 6, or 12 for a torus. Its control values bound the error for all t. With the test of a start this proves that the whole curve is right and never jumps, and the result can be stored with the curve. *To refute it:* count the intervals of the 88 parts of the benchmark that pass without a new node. Below about 90%, the nodes are placed badly.
5. **Counting as an audit.** The table of ovals is a free test, and so is "every common ruling appears as a line". For two quadrics the type follows from the signs of det(A + λB), independent of the solver. A solid built on a wrong section curve can pass `check` and all laws of volume, because each use of the curve is wrong in the same way. *To refute it:* run the count over the random booleans. If rounding makes it disagree more than once in a million pairs, it needs a tolerance of its own and is no judge.

## Sources

Read in full or in their main text:

- M. Hohmeyer, ["A surface intersection algorithm based on loop detection"](https://doi.org/10.1142/S021819599100030X), 1991. The article, not the thesis.
- A. Zundel, T. Sederberg, ["Surface intersection loop destruction"](https://scholarsarchive.byu.edu/facpub/1150), 1996
- N. Patrikalakis, T. Maekawa, W. Cho, "Shape interrogation for computer aided design and manufacturing", Hyperbook edition, chapter 5 with [its section on starting points](https://web.mit.edu/hyperbook/Patrikalakis-Maekawa-Cho/node109.html) and [chapter 6](https://web.mit.edu/hyperbook/Patrikalakis-Maekawa-Cho/node122.html). It says that marching from border points alone does not find loops.
- S. Plantinga, G. Vegter, ["Isotopic meshing of implicit surfaces"](https://doi.org/10.1007/s00371-006-0083-6), 2007. The method proves the right topology for a regular value only, and does not end at a singular point.
- C. Tu, W. Wang, B. Mourrain, J. Wang, ["Signature sequence of intersection curve of two quadrics"](https://arxiv.org/abs/cs/0701121)
- H. Edelsbrunner, D. Morozov, A. Patel, ["Quantifying transversality by measuring the robustness of intersections"](https://arxiv.org/abs/0911.2142)

Read in part, with the theorems used here:

- L. Dupont, D. Lazard, S. Lazard, S. Petitjean, "Near-optimal parameterization of the intersection of quadrics", parts [I](https://doi.org/10.1016/j.jsc.2007.10.006), [II](https://doi.org/10.1016/j.jsc.2007.10.012) and [III](https://doi.org/10.1016/j.jsc.2007.10.007), 2008
- M. Burr, S. Choi, B. Galehouse, C. Yap, ["Complete subdivision algorithms II"](https://arxiv.org/abs/1102.5463)
- J. Hauenstein, F. Sottile, ["alphaCertified"](https://arxiv.org/abs/1011.1091)
- A. Guillemot, P. Lairez, ["Validated numerics for algebraic path tracking"](https://arxiv.org/abs/2401.17973)
- K. Lee, ["A priori bounds for certified Krawczyk homotopy tracking"](https://arxiv.org/abs/2512.01355)
- P. Bendich, H. Edelsbrunner, D. Morozov, A. Patel, ["Homology and robustness of level and interlevel sets"](https://arxiv.org/abs/1102.3389)
- D. Cohen-Steiner, H. Edelsbrunner, J. Harer, ["Stability of persistence diagrams"](https://doi.org/10.1007/s00454-006-1276-5), 2007

Only the abstract or a statement was read: Sederberg and Meyers 1988, [Sederberg, Christiansen and Katz 1989](https://doi.org/10.1016/0010-4485(89)90058-4), and Montaldi 1986, whose theorem was read as it is stated in [arXiv 1210.5971](https://arxiv.org/abs/1210.5971). Ye and Maekawa 1999 was read through the Hyperbook.
