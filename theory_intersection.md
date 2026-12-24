# Intersection: what the theory says, and whether our code holds to it

Area `intersection`, 24 December 2026. I read `intersect/`, `geom/section.rs` and `math/poly.rs` in full on the live branch `kernel` (commit 1485d75). I ran the probes on the frozen copy `scratchpad/review`. In both copies `branches.rs`, `net.rs`, `section.rs`, `pierce.rs` and `poly.rs` are the same files, and `surfaces.rs` differs only in the free-form part. So every finding on exact surfaces applies to the live branch by reading, but was run only on the frozen one. Paths are below `crates/heartwood/src`, and line numbers are those of the live branch.

Three labels say where a statement comes from:

- **[paper]** is a result from a cited source. Section 1.12 lists each source and how much of it I read.
- **[own]** is something I worked out for this report. Nobody else has checked it.
- **[suspected]** is something I believe and have not shown.

**The short answer.** Away from touching points the free-form solver has a proof, which I write out in 1.2. The exact pairs handle 63 of 82 inputs that cover the types theory lists. All 15 wrong rows have one cause: a cone's apex that lies on the other surface, or a straight line that both surfaces share. One of them gives a solid with a wrong volume that `check` and `audit` accept. One closed formula covers all 15, and a prototype of it was right in every case (3.1).

## Files beside this report

| File | What it does |
|---|---|
| `theory_intersection_types.rs` | The table of 82 types against an independent search on a grid. Arguments: turns, name filter, largest move |
| `theory_intersection_roots.rs` | Curves that touch a surface to order 2, 3 and 4 |
| `theory_intersection_jump.rs` | Thin crescents on large rings: does the section curve jump, and does it stay on the surfaces |
| `theory_intersection_crescent.py` | Follows one such evaluation step by step |
| `theory_intersection_solids.py` | The faults as solids, against counted random points |
| `theory_intersection_ruling_occ.py` | The worst one against OpenCASCADE and slices |
| `theory_intersection_apex.py`, `_cones.py` | Prototype of the main change |
| `theory_intersection_valley.py` | Prototype for cusps and tacnodes |
| `theory_intersection_noise.py` | Rounding in the subdivision of rational nets |
| `theory_intersection_output.txt` | What all of them printed |

To run a `.rs` file, copy it to `crates/heartwood/examples/t_intersection_<name>.rs`.

# 1. What the theory says

## 1.1 Crossing and touching

Take a face of surface A and let f be the signed distance of its points from surface B. The intersection is the set f = 0 on A.

Where the normals of A and B differ, the gradient of f on A is not zero. The set f = 0 is then a smooth curve near that point, by the implicit function theorem. The surfaces **cross** there. Where the normals are parallel, the gradient is zero and the surfaces **touch**. Everything difficult happens at touching points.

Sard's theorem says that almost every small shift of B removes all touching points. It does not say how far from touching the shifted surfaces are. So a shift makes an algorithm end with probability one, and gives no bound on its time. `free/mod.rs` uses it this way (`SHIFTS`).

## 1.2 A proof that no branch is lost, away from touching points

The papers have several tests that exclude a closed loop:

- Sederberg and Meyers (1988) [abstract only]: if the normals of both patches fit into cones that can be separated, there is no closed loop.
- Hohmeyer (1991, Theorem 1) [paper]: if one plane through the origin separates the normals of A from those of B, and another separates the normals of A from the negatives of those of B, then the intersection has no loop and no singular point inside. It runs one way along the cross product of the two plane normals. Hohmeyer needs no assumption on the shape of the parameter domain, which Sederberg's version does.
- Zundel and Sederberg (1996) [paper]: a ladder of cheaper and dearer tests of this kind.

**Our solver uses none of these.** It uses a sharper test on each pair of cells, and I found no proof of it in the code or in our notes. Here is one [own].

*Setting.* A cell of patch x has its middle derivative w in direction s, and bounds on how far the true derivative can be from w: at most `turn` in length and `turn_n` along the middle normal n_x. A cell of patch y has a middle normal n_y, and its normals, scaled to 1 along n_y, differ from it by at most `tilt`. Let c = |n_x · n_y| and q = sqrt(1 - c²).

*Theorem 1.* If |w · n_y| > turn_n · c + turn · q + lean + turn · tilt, where `lean` bounds the part of w along the change of normal, then every curve t = const of the cell meets the other cell at most once, and it crosses there.

*Proof.* Suppose x(s1, t) and x(s2, t) both lie on the cell of y. Their difference divided by s2 - s1 is the mean of the derivative along the way, so it is w + d with |d| ≤ turn and |d · n_x| ≤ turn_n. Both points lie on y, so the same difference is a combination of the means of y_u and y_v along the straight way between their parameters. It is therefore perpendicular to N, the cross product of these two means, scaled to N = n_y + e with |e| ≤ tilt. So 0 = (w + d) · (n_y + e). The four terms are w · n_y, then d · n_y, which is at most turn_n · c + turn · q, then w · e, at most `lean`, and d · e, at most turn · tilt. The first is larger than the sum of the others, which is a contradiction. If the two points move together, the same bound shows that the derivative is not tangent to y, so the curve crosses. ∎

*Consequences.* In a settled pair the intersection is a graph over t. No loop fits in, every arc ends on a side of a cell, and the end points sorted by t belong together in pairs: first with second, third with fourth. The code needs exactly these three facts, in `line`, `ends` and `link`.

*Theorem 2 (a whole run).* Assume that `roots` finds every point on the sides of the cells, that the bounds on derivatives hold with rounding, and that the run ends without a zone and without a grazing pair. Then the curves returned are all components of the intersection of the shifted surfaces, each with the right ends.

*Proof.* Every pair is empty, split or settled. Pairs cover all pairs of points in the region. Theorem 1 gives the arcs in settled pairs, and arcs of neighbouring pairs share their end points. ∎

*Down to which size.* The shift is at most 5.3e-9 mm for models up to 6e4 mm, a nineteenth of the tolerance. Let d be its length. A component of the original intersection survives the shift if the strip |f| ≤ d around it has f = d on one side and f = -d on the other (1.8). So the proof covers every loop that goes deeper than 5.3e-9 mm. On a surface of radius 100 mm such a loop is 2 µm across, and nothing in the search depends on this width.

*Cost.* The slack shrinks with the cell size h and the left side stays. So a pair settles once h is below a constant times sin(angle) divided by the curvature. The depth grows with the logarithm of the angle. At a touching point it never ends, for any test of this kind. That is why 1.3 is needed.

**Where the guarantee stops at a border.** The root finder on cell sides (`roots.rs`) is a branch and bound with second derivatives. It accepts a root when a contraction factor is at most 0.2, which proves that the root is the only one there. Roots it cannot separate become `vague` and lead to another shift. This part has a proof too. The exception is the series in `along` and `on_smooth`: 14 terms are accepted when the last three are below the noise, and nothing bounds the rest.

## 1.3 At a touching point

Montaldi's theorem on contact [statement read only] says that the kind of contact depends on f alone, up to a change of coordinates and a factor that is not zero. So it is enough to study one function of two variables.

**Morse lemma** [standard]. Where the matrix H of second derivatives of f is regular, f looks like ± s² ± t² after a smooth change of coordinates. With f = 0 at the point, the set is one point (det H > 0) or two curves that cross (det H < 0).

**Splitting lemma** [standard]. Where H has rank 1, f looks like ± s² + r(t), with r starting at order 3 or higher. The rest term r decides everything:

| r(t) | Set f = 0 | Example among our surfaces |
|---|---|---|
| t³ | Cusp | Cylinder in a ring, thick enough that one difference of curvatures vanishes |
| + t⁴ | One point | |
| - t⁴ | Two curves that touch (tacnode) | Cylinder of radius 0.5 along y through (2, ·, 0.2), in the ring 2/0.7 |
| 0 | A curve of contact | Ball in a tube, cone tangent to a cylinder |

The tacnode by hand [own]: the two surfaces touch in (2, 0, 0.7), and y runs along the ring there. Write s for y. With k = sqrt(1.4), the two branches are x - 2 = s²/(4(k - 1)) and x - 2 = -s²/(4(k + 1)), up to higher powers of s.

So second derivatives alone do not classify a contact when det H = 0. The Hyperbook of Patrikalakis and Maekawa (section 6.4.1, after Ye and Maekawa 1999) calls that case "tangential intersection curve". This is too strong, as the first three rows show.

**When may a zone be cut out?** The code cuts a box around a touching point and joins the branches that cross its border. This is right only if the box holds nothing else. A count at the border does not show that. Burr, Choi, Galehouse and Yap (2011, Lemma 15) [paper] prove such a count only for boxes below a separation bound, which exists for polynomials with integer coefficients. Without one, bounds on H are needed.

*Theorem 3 (zone)* [own]. Let the box be convex.
(a) If H is definite everywhere in it, there is at most one critical point, and the set f = 0 is at most one closed curve or arcs that end on the border.
(b) If there is a fixed direction e with e · H e > 0 everywhere, and a fixed direction g with g · H g < 0 everywhere, there is no loop, and at most one critical point. If f = 0 there and the border is crossed 4 times, the set is exactly one crossing.

*Proof.* The difference of gradients at p and q is the mean of H along the way, applied to p - q. In (a) the mean is definite. In (b) the mean has the same two signs along e and g, so its determinant is negative. In both cases it is regular, so two points cannot both have gradient zero. In (b) a loop would enclose a smallest or largest value, which needs a semidefinite H. Four arms leave a crossing, and as there are no loops each of them reaches the border. ∎

**"H is indefinite everywhere" is not enough for (b)** [own]. Take f = e^x cos y - x - 1. Its determinant is -e^(2x), negative everywhere. It still has critical points at (0, 0) and at (0, 2π), and f = 0 at both. A box around both looks like a saddle at every point and holds two crossings. So a test for a saddle must keep the directions e and g fixed over the box. Bounds on each entry of H around its value in the middle do this. Eight samples do not, and neither does the sign of det H at every point.

*Theorem 4 (valley)* [own]. Let f_ss > 0 on the box |s| ≤ S, |t| ≤ T, and f > 0 on the sides s = ± S. Let r(t) = min over s of f(s, t). Then over each t the set f = 0 has two points, one or none, as r(t) is negative, zero or positive. Its components are the intervals of r < 0. If f changes by at most ε anywhere, r changes by at most ε.

*Proof.* On each line f is strictly convex and positive at both ends. For the last sentence, the minimum of a function moves by no more than the function does. ∎

This turns **every** contact of rank 1, of any order, into a question about one function of one variable: cusps, tacnodes, curves of contact, and near misses of all of them. It is what `branches.rs` does in closed form for rulings and circles. Nothing like it exists for the net or for free-form surfaces. Contacts of rank 0, where all curvatures agree, stay outside. Among exact surfaces I know of them only on pipe elbows and S bends, which have their own code.

## 1.4 Following a branch without jumping

A step is certified when one can prove that the new point lies on the branch of the old one. Four ways are known:

- **Alpha theory** (Smale; Hauenstein and Sottile 2011) [paper]: one number α from all derivatives at the point. α < 0.157671 certifies the point, and the root lies within 2β.
- **Moore boxes with Krawczyk's test** (Guillemot and Lairez 2024) [paper]: a box that is proved to hold one root moves along the curve. In their tests this took 2 to 3 times as long as uncertified tracking.
- **Step bounds in advance** (Lee 2025, Theorem 2) [paper]: a formula for the step from bounds on the derivative in t.
- **Cells in which the curve is a graph** (1.2). Our two tracers use this. A point is solved for as the only root on a line inside a settled cell, so no jump is possible, and it costs nothing extra.

The fourth is the cheapest, because the cells are there already. `net.rs` (`solve_at`) keeps to it in full. `free/curves.rs` (`land`) keeps to it inside the cell. In the 5 % of slack that it allows around the cell nothing proves it.

**After the trace the cells are thrown away**, and `section.rs` solves with Newton from a cubic. For that step there is a cheap test [own], from Kantorovich's theorem. Let a and b be the distances of the start from the two surfaces, c the cosine between the two normals there, and K the root of the sum of squares of the largest curvatures of both surfaces nearby. The third equation is a plane across the curve.

> If sqrt(a² + b²) ≤ (1 - |c|) / (2K), Newton converges to a root, and this is the only root in a ball of radius sqrt(1 - |c|) / K.

*Proof.* The rows of the Jacobian are the two normals and the direction of the curve. When the direction is along the cross product, the smallest singular value is sqrt(1 - |c|). The Jacobian changes by at most K per length. Kantorovich's condition is |J⁻¹|² K |residual| ≤ 1/2. ∎

If this holds for every t between two nodes, the solutions form one continuous curve that starts and ends in the nodes. That proves the right branch. The numbers a, b and c are already computed in the first Newton step.

*Example.* A plane cuts a crescent of depth δ off a ring of tube radius r. Its half width is w = sqrt(2 r δ), and 1 - |c| is about w²/(2 r²). The test then says that the start must be off by less than δ/2. If the cubic's guess falls near the middle of the crescent, it is off by about δ and the test fails. This is exactly where our curves are wrong (3.3).

## 1.5 A point fixed by a guide

A section curve stores two surfaces and a guide h(t). The point is on both surfaces and in the plane (p - h) · h' = 0. Three facts [own]:

- The point is fixed as long as det(n_a, n_b, h') is not zero. This needs that the surfaces cross and that the guide does not run across the curve.
- The speed is (|h'|² - (p - h) · h'') / (x · h'), with x the unit direction of the curve. The parametrisation is regular as long as p is nearer to the guide than the guide's radius of curvature. The cubics are off by about θ⁴/(384 κ), with θ the angle between nodes and κ the curvature of the curve. At θ = 0.3 this is 2e-5 of the radius, so the condition holds with room.
- Near a crossing with principal differences of curvature λ1 and λ2, the sine of the angle at distance s is about sqrt(|λ1 λ2|) s. The error of the point grows like ε / (sqrt(|λ1 λ2|) s). With ε = 1e-15 and curvatures of 1, a point 1e-6 from the crossing is known to 1e-9. At a cusp the angle falls like s^(3/2) [own, from s² = t³], and at a tacnode like s² between the two branches.

At the apex of a cone there is no normal at all, so none of this holds there. The direction of the curve at the apex is a ruling of the cone (1.6), and has to come from outside.

## 1.6 Two quadrics

**Classification.** Two quadrics A and B span a pencil A + λB. The roots of det(A + λB) and the ranks at them give the Segre symbol. For pencils that are not singular, Tu, Wang, Mourrain and Wang (2007) [paper] list 35 types with different shape. Dupont, Lazard, Lazard and Petitjean (2008, part II) [paper] list all pencils, with the singular ones.

**Which of the 35 can our surfaces make?** [own] A cylinder or a cone is a member of the pencil with rank 3 at a real root. Two of them need two such roots. This leaves [1111], [211], [22], [31] and [(11)11] with real roots. A ball adds compact types. In total 17 of the 35 can occur: 1, 2, 3, 5, 6, 7, 9, 11, 13, 14, 15, 16, 17, 19, 20, 24 and 25. Type 15 needs both halves of a double cone, so with our half cones it looks like type 7. Added to these are three singular families: a common apex, parallel cylinders, and two surfaces that touch along a ruling.

**The papers disagree on one point.** Tu and others say that det(A + λB) vanishes for all λ "if and only if A and B are two singular quadrics sharing a singular point". Dupont and others (part II, Table 2) list the pencil [1{3}] with "no common singular point: conic and double line". The second is right. A cylinder and a cone that touch along a ruling are an example that our users can draw: every member of the pencil touches the same plane along that line, so none is regular [own]. A classifier built on the first paper's statement would treat this pair as a common apex.

**A common ruling.** In type 9 the intersection is a line and a cubic. Along a ruling a cone has one tangent plane, which ends at the apex. If the two tangent planes along the common line differ, the surfaces cross at every point of it except the apexes. So the cubic can meet the line only at an apex, or at infinity on a cylinder [own].

**A closed formula when an apex lies on the other surface** [own]. Let P be the apex of cone k, w(u) the unit direction of its ruling at angle u, and let the other quadric read a v² + 2 b v + c on the point P + v w(u). P is on the quadric, so c = 0 for all u, and

> v(u) = -2 b(u) / a(u).

There is one point per ruling, no square root and no branch point. As functions of u, a has degree 2 and b has degree 1. The whole classification is then in the zeros of two small polynomials:

- A zero of b is a passage through the apex. The direction there is the ruling w(u) itself.
- A zero of a is an end at infinity.
- A common zero is a common ruling. For different apexes there is at most one: the line through both apexes, or the direction of the cylinder. So its angle comes from geometry and not from a root finder. Divide it out once if the surfaces cross along it, and add the ruling as a line. Divide it out twice if they touch along it, and add nothing.
- If the other surface is a cone with the same apex, b is zero, and the zeros of a are the common rulings. Half cones have at most 2.

With t = tan(u/2), v(u) w(u) is a fraction of two polynomials of degree 4. After dividing by a common ruling the degree is 3, and after dividing twice it is 2. These are the nodal quartic, the cubic and the conic of the tables. So these curves are exact NURBS curves.

**All types, and what our code does.** "Right" counts 12 runs in 6 random positions with both orders of the surfaces. A run is right if the number of parts and nodes is the one theory gives, no point of the grid search is lost, and all points lie on both surfaces.

| Type | Set | Pairs, with right runs of 12 |
|---|---|---|
| 1 [1111] | Two ovals | cylinder and cylinder 12, cylinder and cone 12, ball and cylinder 12, cone and cone 12 |
| 2 | Nothing | cylinders 12 |
| 3 | One oval | cylinders 12, ball and cylinder 12, cones 12 |
| 5 [211] | Figure eight | cylinders 12, ball and cylinder 12 |
| 5, node in an apex | Figure eight | **ball and cone 6, cylinder and cone 5** |
| 6 | Oval and a point | cylinder and cone 12, **ball and cone 0 (panic)** |
| 7 | One point, from outside | ball and cylinder 12, cylinders 12 |
| 9 [22] | Line and cubic | **cylinder and cone 2, 1 and 1; two cones 0; two cones facing each other 3** |
| 11 [31] | Cusp | cylinder and cone 12, **ball and cone 0** |
| 13 [(11)11] | Two conics, 2 nodes | cylinders 12, cylinder and cone 12, cones 12, cones with one conic at infinity 12 |
| 14 | Two conics apart | cylinder and cone 12, ball and cylinder 12, cones 12 |
| 16, 17 | Nothing, one circle | ball in cylinder 12, two balls 12 |
| 19, 20 | Contact on a circle, nothing | ball in tube 12, balls with one centre 12 |
| 24, 25 | Circle and point, one point | ball and cone 12, two balls 12 |
| [1{3}] | Conic and double line | **cylinder in cone 6, two cones 6, two cones facing 4; the same from outside 2** |
| Common apex | 0 or 2 rulings | one inside the other 12, **2 rulings: equal angles 0, other angles 0** |
| Parallel cylinders | 2 lines, contact | 12, 12 |
| Plane and cylinder | Ellipse, 2 lines | 12, 12 |
| Plane and cone | Parabola, hyperbola, 2 rulings, contact, apex only | 12, 12, 12, 12, 12 |
| Ball outside an apex | One point | 12 |

Moving the second surface by 1e-9 to 1e-2 mm gave no fault in 320 runs of type [1111] and 450 of type [(11)11]. Near the types in bold the faults go on when the second surface is moved a little: up to 3e-8 mm in the cases of [211] that I looked at, and up to 1e-5 mm for [22], where 3 % of the curve was lost. I did not look for the largest such move.

## 1.7 Sections of a torus

A torus and a plane meet in a curve of degree 4. Let β be the angle between the plane's normal and the axis, s = R sin β, and k the distance of the plane from the centre. The type changes at k = ± (s + r) and k = ± (s - r) [own]. This gives ten types, and all ten are right in 12 of 12 runs: contact from outside, one oval, a figure eight with loops side by side, two ovals side by side, a figure eight with one loop in the other, two nested ovals, the Villarceau circles at s = r and k = 0, contact along a circle, two circles through the axis, and two across it.

| Pair | Types right in 12 of 12 | Not right |
|---|---|---|
| Torus and ball | Inscribed, one node, coaxial | |
| Torus and cylinder | Through the tube, pipe elbow, two nodes, across (4 loops), contact in the hole | **Tacnode 0, cusp 0, steeper cusp 0: all `Unknown`** |
| Torus and cone | General, coaxial | **Apex on the torus 0: `Unknown`** |
| Torus and torus | Linked and apart, parallel axes (4 nodes), S bend, smaller bend, bend out of the plane | |

`Unknown` is an honest refusal. Theorem 4 covers the cusps and the tacnode.

For a check of results: a plane or a ball meets a torus in at most 2 closed ovals, and any other quadric in at most 6 [own]. Two quadrics meet in at most 2. This is Harnack's bound, genus plus one, for a curve that does not fall apart into simpler ones. The genus is at most 1 for a plane or ball, because the torus counts twice along a circle at infinity, and at most 5 for the other quadrics.

## 1.8 "Meeting by more than the tolerance"

**Persistence.** Cohen-Steiner, Edelsbrunner and Harer (2007) [paper] prove that the persistence diagram of f moves by at most ε when f does. Critical points themselves are not stable. A flat valley can break up into any number of tiny touches under a change of 1e-15.

**Well groups.** Edelsbrunner, Morozov and Patel (2010) and Bendich, Edelsbrunner, Morozov and Patel (2011) [paper] ask the question a kernel has to ask: which features of f = 0 are still there for **every** function within r of f? Their Point Formula answers it. Take the strip |f| ≤ r. What survives is what both of its borders, f = r and f = -r, can reach. The number of surviving features only falls as r grows.

For decision 10 this gives a definition in one sentence [own]:

> Take the strip where the surfaces are within the tolerance of each other. Each connected part of it counts as a meeting if it borders on both sides, as a contact if it borders on one side, and as coincident surfaces if it has no border.

*Proof of the first part.* If the strip borders on both sides, the distance is above the tolerance at one end of a path in it and below minus the tolerance at the other. Every function within the tolerance changes sign on the way. If it borders on one side only, f shifted by the tolerance has no sign change there. ∎

**What we have.** In one variable `zeros` gives exactly this (1.9). For free-form pairs the live `graze` joins pairs of cells into connected parts and asks whether the surface is on the same side in all of them. That is the same rule, found without the theory. For the net, and for zones of both tracers, the rule is another one: a critical value within the tolerance. For a dip the two rules agree. For a saddle within the tolerance, neither "joined" nor "apart" survives every change of r, and the node we store is one of three right answers. Problems start when several touches lie close together, because each is judged alone.

**No definition removes the jump.** A yes or no must change somewhere. The theorems only say that it changes at depths within the error of the tolerance, and nowhere else.

## 1.9 Curves against surfaces

Along a curve the distance is a function g(t) of one variable. `curve_surface` finds the turning points of the implicit equation on the curve, and `zeros` then walks from one to the next. A sign counts only beyond the tolerance.

*Theorem 5* [own]. Let `turning` hold all turning points of g. Then `zeros` reports a change of side exactly where every function within the tolerance of g has one.

*Proof.* Between a value above the tolerance and the next one below minus the tolerance, every such function changes sign. Conversely, on a stretch without such a change, g + tol or g - tol has no change of sign and is within the tolerance. ∎

The multiplicity of a root matters only as odd or even. Odd is a change of side, even is a touch. The theorem covers all orders at once and never has to decide whether a root is double.

One condition is not met to the letter. The turning points come from the implicit equation F and not from the distance. With F = g · G and G > 0, g at a turning point of F differs from its own nearest extreme by about (g G'/G)² / (2 g''). Where g is of the size of the tolerance, this is of the size of its square, so it changes no answer [own]. It fails only where G goes to zero: at an apex and where a torus crosses its axis.

I tested this on 5,600 lines and circles that meet a torus, a cylinder or a cone to order 2, 3 and 4 and near the apex, moved off by 1e-10 to 1e-1 mm, at sizes 1 and 100. **There was no wrong answer.** In 3,239 of the runs the curve changes sides, up to 4 times, and 1,380 runs hold a touch. The reference is a grid of 8,000 places that lie closer together near the contact. It uses the same distance function, so it tests the search and not the distance. Six runs came too close to the tolerance to have one right answer.

For free-form surfaces `pierce.rs` has no such proof, because its cone of tangents comes from three samples. `freeform.md` finding 5 has the wrong results.

There is no routine for two curves in space. The kernel meets edges with surfaces instead. This is sound: a curve against a surface has a sign on each side, and two curves in space have none.

## 1.10 Rounding

A proof with bounds needs every bound to hold in floating point. There are three constants.

| Constant | Where | What a proof would give | What I measured |
|---|---|---|---|
| `2e-15 * far` | `free/mod.rs:189` | One halving in a direction of degree p adds at most p rounding errors of 1.1e-16 · far. After 30 halvings at degree 3 this is 1e-14 · far, five times the constant | At most 0.55 of the constant for degrees 2, 3 and 5 after 12 halvings, 0.71 for degree 9. No dependence on weights from 1 down to 1e-4 |
| `1e-14 * top` | `net.rs:213` | At least 1.8e-14 · top after 20 halvings in each of two directions of degree 4 | Not measured |
| `1e-14` and `1e-13` | `surfaces.rs`, `poles` | Nothing | Not measured |

So the free-form constant held in all my tests, and it is not a bound. Degrees up to 15 are allowed and those above 9 were not tested.

## 1.11 Where the literature is weaker than people say

- **Marching from border points does not find loops.** The Hyperbook (5.8.2.3) says it: border points and points with parallel normals are both needed, and the tests must be exact or use rounded intervals.
- **Plantinga and Vegter (2007)** prove the right topology only for a regular value. Their method does not end at a singular point.
- **Hohmeyer** names "special case code" for surfaces that touch and does not describe it.
- **Exact methods** (Dupont and others, Tu and others) need rational input. With f64 input every special type becomes a general one nearby, at depths of 1e-16. A kernel must therefore decide with a tolerance, and none of these papers says how.

## 1.12 Sources

| Source | Read |
|---|---|
| Hohmeyer, "A surface intersection algorithm based on loop detection", 1991 | The article. The thesis is a scan without text, and I did not read it |
| Zundel, Sederberg, "Surface intersection loop destruction", published 1996 as "Loop destruction using Bézier clipping", BYU ScholarsArchive | Main text |
| Patrikalakis, Maekawa, Cho, "Shape Interrogation" Hyperbook, MIT | Chapters 5 and 6 |
| Plantinga, Vegter, "Isotopic meshing of implicit surfaces", 2007 | Main text |
| Burr, Choi, Galehouse, Yap, "Complete subdivision algorithms II", arXiv 1102.5463 | Main theorems and lemmas |
| Tu, Wang, Mourrain, Wang, "Signature sequence of intersection curve of two quadrics", arXiv cs/0701121 | Main text |
| Dupont, Lazard, Lazard, Petitjean, "Near-optimal parameterization of the intersection of quadrics" I to III, 2008, HAL | Tables and theorems of II, parts of I and III |
| Hauenstein, Sottile, "alphaCertified", arXiv 1011.1091 | Theorems |
| Guillemot, Lairez, "Validated numerics for algebraic path tracking", arXiv 2401.17973 | Theorems and timings |
| Lee, "A priori bounds for certified Krawczyk homotopy tracking", arXiv 2512.01355 | Theorem 2 |
| Edelsbrunner, Morozov, Patel, "Quantifying transversality by measuring the robustness of intersections", arXiv 0911.2142 | Main text |
| Bendich, Edelsbrunner, Morozov, Patel, "Homology and robustness of level and interlevel sets", arXiv 1102.3389 | Main theorems |
| Cohen-Steiner, Edelsbrunner, Harer, "Stability of persistence diagrams", 2007 | Main theorem |
| Montaldi's theorem on contact, restated in arXiv 1210.5971 | Statement only |
| Sederberg, Meyers 1988. Sederberg, Christiansen, Katz 1989. Martin and others 2013. Schulz 2009. Montaldi 1986 | Abstract only |
| Ye, Maekawa 1999 | Through the Hyperbook |
| Yang, Jia, Yan 2023 | Slides only |

I could not read, or did not get to: Cheng on vector fields, Kriezis and others, Sherbrooke and Patrikalakis, Grandine and Klein, Krishnan and Manocha beyond a summary of loop tests, Snyder, Markot and Magedson, Bajaj and others, Levin, Miller and Goldman, Lin's thesis, Beltrán and Leykin. I made no search for patents. I know of none on the methods proposed below.

# 2. What we built and whether it holds

| Property | Where | What gives it | Conditions checked? | Verdict |
|---|---|---|---|---|
| A settled pair of cells holds no loop, and its arcs run one way | `free/cells.rs` `judge_patches`, `judge_smooth` | Theorem 1 | Yes, by the slack | Holds |
| The same for surfaces side by side | `side_by_side`, `one_way` | Theorem 1 to second order, with cubic error terms | Yes | Holds |
| All points on cell sides are found | `free/roots.rs` | Contraction with factor 0.2 | Yes. Not for the 14 term series | Holds with a gap |
| Shifts remove special positions | `free/mod.rs` `SHIFTS` | Sard | Not needed: failure leads to a refusal | Holds |
| A free-form zone holds one contact and nothing else | `free/contact.rs` `steady`, `add_zone` | Nothing. Eight samples, and none for `Want::Two` and `Want::Any` | No | Does not hold (`freeform.md` 2 and 3) |
| Contact within the tolerance is dropped | `free/cells.rs` `graze` | The strip rule of 1.8 | Yes, over connected parts | Holds by reading. Not run by me |
| A point of a free-form branch lies on the right branch | `free/curves.rs` `land` | The cell is a graph | Inside the cell yes, in the 5 % around it no | Holds with a gap |
| A net cell with one sign is empty | `net.rs` `sign` | The value lies in the hull of the control values | Yes, up to the constant | Holds with a gap in the constant |
| A net cell with one sign of one derivative is a graph | `net.rs` `slopes`, `graph` | Implicit function theorem, complete roots on the sides | Yes | Holds |
| Points between nodes stay on their branch while tracing | `net.rs` `refine`, `solve_at` | The root on the line is the only one in the cell | Yes | Holds |
| A net zone holds one contact | `net.rs:516` `add_zone` | Nothing. A zone is kept even when the count at its border is wrong | No | Not proved. No input found (3.4) |
| The signs of `reach` give the type of two quadrics | `branches.rs` `stretches`, `zeros` | Theorem 5 | One condition fails: a ruling may hold no root, one or two, but not all points | Does not hold for a common ruling or apex |
| Turning points of `poly` include those of `reach` | `branches.rs`, comment on the trait | True for a ball and a cylinder. Not for a cone | No | The comment is wrong. No harm, by 1.9 |
| "Within the tolerance all the way round" means no curve | `branches.rs:118` `Everywhere` | The strip rule of 1.8, if a(u) keeps its sign | No | Does not hold for a common apex (3.2) |
| A closed branch has at least two points | `branches.rs:92`, `:326` | Nothing | No | Does not hold: panic (3.2) |
| A curve ends in an apex along the cross product of the normals | `section.rs:115` | Nothing. There is no normal at an apex | No | Does not hold (3.1) |
| A point of a section curve lies on both surfaces | `section.rs:465` `slide` | Newton converges if the start is close enough (1.4) | No. It stops and returns the start | Does not hold on thin crescents (3.3) |
| A section curve never jumps to its neighbour | `section.rs` `place` | 1.4, if it were tested | No | Not proved. No jump in 1.2 million points on 30 crescents |
| The parametrisation is regular | `section.rs` `d1` | 1.5 | No, but there is room for a factor of 1e4 | Holds away from contacts |
| `isolate` finds all roots | `math/poly.rs:334` | Descartes' rule | Yes, to depth 30. Roots exactly at an end are not reported, and callers test the ends | Holds, up to pairs closer than 5e-7. `geometry.md` found these lost together, so the signs stay right |
| `turning_points_of` finds all turning points | `math/poly.rs:420` | Nothing. A model is accepted after 3 samples | No | Not proved |
| Crossings of a curve and an exact surface | `mod.rs:16`, `zeros` | Theorem 5 and the remark on G | Not at an apex | Holds. 5,600 runs without a fault |
| Crossings of a curve and a free-form surface | `pierce.rs` | Nothing. The tangent cone comes from 3 samples | No | Does not hold (`freeform.md` 5) |
| Rounding bounds | 1.10 | Standard analysis gives larger numbers | No | Not proved |

**Checked and right, though I first thought otherwise.** Two nearly parallel cones with equal angles looked as if they lost 100 % of their curve. My reader had sampled a curve of 2000 mm evenly and stepped over the 8 mm of interest. With points between the nodes, 82 runs lost nothing.

# 3. Changes, the worst first

## 3.1 Sweep the cone whose apex lies on the other surface

**Where.** `intersect/surfaces.rs:606` (`ruled`), `intersect/branches.rs:118`, `geom/section.rs:115`.

**What goes wrong.** `Rulings::root` returns one point per ruling and side. A ruling that lies wholly on the other surface is 0/0 at one angle and is never represented. With a common apex all three coefficients vanish and `stretches` returns no curves. At an apex the section curve gets an arbitrary direction, so its first piece is wrong.

**The smallest input that hurts.** A cylinder of radius 1 and height 6, and a cone with its apex at (1, 0, -2), half angle 25° and height 3.5. The cone's axis leans by 25° from z towards azimuth 90°. They share the ruling x = 1, y = 0.

| Operation | Returned | Right |
|---|---|---|
| Common part | 2.4183 | 1.7292 |
| Cylinder minus cone | 16.4312 | 17.120 |
| Union | 26.1941 | 26.883 |

OpenCASCADE gives 1.729218 and slices give 1.7296. **`check` passes, `audit` passes, and the three volumes agree with each other to 1e-12.** Nothing we have finds this fault, because the wrong curve is used the same way everywhere. The answer depends on the frame of the cylinder. With its x axis along (1, 0, 0) the boolean is refused.

Other results of the same cause:

| Input | Result |
|---|---|
| The same with the cone leaning towards azimuth 50° | 0.4895, right is 0.3415. The volumes contradict each other by 0.1 and 0.17, with no complaint |
| Towards 130° and 180° | Refused |
| Apex on a ball of radius 1, half angle 30°, tilted 10°, 30° or 60° | Panic, see 3.2 |
| Apex on a ball, tilt 80° | Common part 0.4440, right is 0.080. Only `audit` complains |
| Apex on a cylinder wall, tilt 70°, half angle 45° | The volumes contradict each other by 0.011 and 0.034, with no complaint |
| Two cones with one apex and two common rulings | Both lines lost in 24 of 24 runs, the boolean is refused |
| **Post with 5° draft, one side in the wall of a cylinder of radius 5** | Refused for azimuths 90°, 130° and 180°. There is no apex in either body, only in the surfaces |

The last row is an ordinary part.

**The change.** In `ruled`, when the apex of a cone is within the tolerance of the other surface, sweep that cone with the formula of 1.6 and not with `trace`:

1. Take a(u) and b(u) as trigonometric polynomials of degree 2 and 1 from their coefficients, not from samples.
2. If the other surface is a cone with the same apex, the common rulings are the zeros of a. Return them as lines from the apex.
3. Look for a common ruling by geometry: the line through both apexes, or the direction of the cylinder. Its angle against both axes must fit within the tolerance over the region. If there is one, divide a and b by it, once if the normals along it differ, and twice if not. In the first case add the ruling as a line. When two cones face each other it ends at the second apex.
4. Cut the circle at the remaining zeros of a and b. Keep the pieces with v > 0 on the right half of the other cone.
5. Hand each piece to `SectionCurve` with the ruling w(u) as its direction where it ends in the apex. `SectionCurve::new` needs an argument for this.

An apex that is off by less than the tolerance is treated as if it were on the surface. The points then lie on the cone and within the tolerance of the other surface, and `slide` moves them onto both where it can.

**Evidence.** The prototype `theory_intersection_apex.py` ran the 16 failing kinds of input, among them the drafted post. All 16 were right in 8 of 8 random positions. Nothing was lost, and the farthest point was 4e-14 mm off. The prototype places the apex exactly on the surface. I did not try it with the apex slightly off.

**Cost.** One distance per apex for all other pairs. For these pairs there is less work than today: no square root, no marks, and two polynomials of low degree.

**Test.** Put `theory_intersection_types.rs` into the tests as it is, with 82 rows. Add the solids above with volumes from OpenCASCADE, and the laws |A| = |A - B| + |A ∩ B| and |A ∪ B| + |A ∩ B| = |A| + |B|.

## 3.2 Stop the panic, and do not take "zero everywhere" for "nothing"

**Where.** `intersect/branches.rs`, three places. These are small and worth doing before 3.1.

- `sample`, closed case (line 326): the push has no test for the number of points. The open case has one.
- `goes_on` (line 92): `end` reads `c.points[n - 2]` before `closed` is looked at. A closed curve of one point then ends in "index out of bounds: the len is 1".
- `stretches` (line 118): `Everywhere` returns no curves. This is right for a ball in a tube, where the surfaces are within the tolerance all the way round. It is wrong when the rulings of two cones with one apex coincide. The two cases differ in `sw.poles()`: it is empty in the first and holds the common rulings in the second. So set `lost` only if `poles()` is not empty. A change that refuses all of these would break pairs that are right today.

**Input.** A ball of radius 1 and a cone with its apex on it, half angle 30°, axis tilted 10° from the radius. All three booleans end with `InternalError`. In the table 12 of 12 runs panic.

**The change.**

```rust
// sample, closed case
let points = dedup(pts.iter().map(|p| p.1.unwrap()));
if points.len() >= 3 {
    out.curves.push(Traced { points, closed: true });
}
return;

// goes_on, first line
if a.closed || b.closed || a.points.len() < 2 || b.points.len() < 2 {
    return false;
}
```

I have not run these three changes. A closed curve of one point is a real contact, but `ruled` already adds the apex to the singular points, so nothing is lost with it. Cost: nothing. Test: the rows "oval + point", "same apex" and "touch along circle".

## 3.3 A section curve must not return a point that is off its surfaces

**Where.** `geom/section.rs:465` (`slide`), and the constructor.

**What goes wrong.** When a Newton step would make the error larger, `slide` stops and returns the point it has. Nobody is told.

**Input.** A ring with radii 1000 and 1 mm, cut by a plane 1e-5 mm below its top at one side. The section is a crescent 9e-3 mm wide.

| Ring | Depth | Points off by |
|---|---|---|
| 1000 / 10 | 1e-5 | 9e-6 |
| 1000 / 1 | 1e-5 | 1e-5 |
| 1000 / 1 | 1e-4 | 9e-5 |
| 10000 / 10 | 1e-3 | 9e-4 |
| 100000 / 100 | 1e-2 | 9e-3 |

The last value is 90,000 times the tolerance. Rings of radius 10 and 100 were right. By hand (`theory_intersection_crescent.py`), Newton converges from anywhere outside the crescent, up to 20 half widths away. It also converges from half way in. It fails when the guess lies within about a tenth of the half width from the middle, where the normals are parallel. The test of 1.4 says the same.

**The change.**

1. In the constructor, evaluate the middle of each interval. If the test of 1.4 fails there, add a node, found by moving from the last node and not from the cubic. The error of a cubic falls with the fourth power of the step, so in the example two times as many nodes are enough.
2. In `slide`, halve a step that makes the error larger, up to 5 times, before giving up.
3. Return whether the error came below the noise. The tracer turns `false` into `Unknown`.

**Cost.** One evaluation per interval when the curve is built, and a comparison per evaluation later. The 30 crescents had 89 to 541 nodes.

**Test.** `theory_intersection_jump.rs` as it is, with a limit of 1e-9 mm.

**The stronger form.** Between two nodes the implicit equation of an exact surface along the cubic is a polynomial of degree 6, or 12 for a torus. Its control values bound the error for all t. The test of 1.4 with this bound proves the whole curve, and proves that it never jumps.

## 3.4 Prove the zones

**Where.** `net.rs:516` (`add_zone`) and `free/contact.rs` (`steady`).

**What is missing.** A zone in `net.rs` is taken after a count at its border, and after 14 halvings it is taken even with a wrong count. I found no input that goes wrong. By my estimate a second contact at the distance 0.08/κ could hide an overlap 5e-5 mm deep at a radius of 100 mm, but a quadric on a torus may not be able to make one. For free-form surfaces wrong results are known (`freeform.md` 2 and 3), and the repair there covers analytic partners only.

**The change.** Test the condition of Theorem 3 on the second differences of the net that the cell has already. Turn them into the principal directions e and g at the contact. For a dip, both must keep their sign over the zone and the determinant must stay positive. For a saddle, the value along e must stay positive and the one along g negative. Halve the zone until this holds. If it never does, use 3.5. Return `Stuck` when the border count is wrong, and never the last zone that fitted. `holds_shape` in `freeform_fixes.patch` tests the smaller eigenvalue against the error of the slopes. That implies the condition of Theorem 3, so it is right as it is. A test that only looks at the sign of the determinant would be wrong, by the example in 1.3.

**Cost.** One pass over second differences per zone. Zones are rare.

**Test.** f = e^x cos y - x - 1 as a free-form patch over [-1, 1] × [-1, 7] against a plane, with two crossings. Also the 24 loops of `freeform_zone.rs`.

## 3.5 Contacts of higher order: solve the valley

**Where.** `net.rs`, where it returns `Stuck` today, and `free/contact.rs` for `Want::Any`.

**What goes wrong.** A cylinder in a ring with a tacnode or a cusp is `Unknown` in 36 of 36 runs, and in 16 of 120 runs with the cylinder moved by up to 1e-2 mm. For free-form surfaces `Want::Any` accepts any count, which joins branches that are apart (`freeform.md` 3).

**The change.** Take the direction e with the larger second derivative. Prove by bounds that f_ss > 0 on a strip along the other direction. Then find r(t), the minimum of f across the strip, and hand it to `zeros` with the tolerance. Each change of side of r is one end of a pair of arms.

**Evidence.** `theory_intersection_valley.py` does this for torus and cylinder. The bound f_ss > 0 was proved with 34 boxes for the tacnode, and 9 and 1 for the two cusps. The number of arms was the right one in every case: 4 for the tacnode, 2 for a cusp, 0 for a contact from inside. It stayed right for moves of ± 1e-10 to ± 1e-4 mm. A contact pushed in by 1e-6 mm shows as a small loop, and one pushed in by 1e-10 mm does not, as decision 10 asks. The prototype counts arms and does not draw them.

**Cost.** Only at contacts that are refused today. I did not measure it in Rust.

## 3.6 Constants with a reason

1. Make the noise of the free-form tracer depend on the degree and the depth: `1.2e-16 * far * (p * halvings_u + q * halvings_v + 4)`. The number of halvings is known in each cell. The result is smaller than today's constant for large cells and larger for deep ones.
2. The same in `net.rs`, with degree 4.
3. In `along` and `on_smooth`, bound the rest of the series. The bounds on second derivatives of the thread are there, so a branch and bound step can check the regions where the series has no root.
4. `turning_points_of` accepts a model after 3 samples. Its callers should use it only for curves whose turning points have no polynomial form, and the comment should say that this step is a heuristic.

**Test.** `theory_intersection_noise.py` with degrees up to 15 and 40 halvings.

## 3.7 Comments and notes to correct

- `branches.rs`, trait `Sweep`: the turning points of `poly` include those of `reach` for a ball and a cylinder, but not for a cone. Say why this does no harm (1.9).
- `docs/research/03-intersection.md` says that the cone test of normals "carries the proof". The code uses the test of Theorem 1. The proof in 1.2 belongs beside `judge_patches`.
- The same note lists "Shared apex: up to 4 lines". That is for double cones. For our half cones it is 2.
- Decision 10 should have the definition of 1.8, so that all solvers can be held to one rule.

# 4. Beyond the literature

I did not find any of these built. All are [own].

**1. The valley as the only code for contacts.** Theorem 4 covers simple contacts too, because they also have a direction with a second derivative that is not zero. One routine could replace the zones with their four kinds of `Want`, their eight samples and their special counts. It would follow long, nearly touching stretches in one strip, where zones today sit side by side and each is judged alone. *Reason to believe in it:* the function r is as stable as f, and critical points are not. *First experiment that could show it wrong:* two free-form sheets that touch along a wavy curve with a gap of 0.5 to 2 times the tolerance. If proving f_ss > 0 takes more than about a hundred boxes per strip, zones are better.

**2. Meeting by more than the tolerance, from two ordinary solves.** The set f = ± tol on A is the intersection of A with an offset of B. For planes, cylinders, cones, balls and tori the offset is a surface of the same kind. So the strip of 1.8 has borders that our solver can find already, and both are regular positions for almost every input. Join the strips and look at which borders each part has. This needs no code for contacts at all. *Use:* first as a judge in random tests, where it is independent of every rule for contacts. *First experiment:* run the type table with moves of 1e-9 to 1e-6 mm, and compare the number of parts with today's. If the offsets themselves touch at common sizes, such as two equal cylinders moved by exactly the tolerance, the idea needs a second value close to the tolerance.

**3. Exact rational curves for all singular pairs of quadrics.** With the formula of 1.6 the curve is a NURBS curve of degree 4, 3 or 2. A curve with a node on two cylinders is rational as well, seen from its node. Then a special position gives a *better* curve than a general one: no Newton, exact ends, and an exact export to STEP. *First experiment:* build the nodal curve of two cylinders of radii 1 and 0.6 this way. Then move one cylinder by 1e-8 mm, and see how far the curve is off both surfaces near the node. If this is more than the tolerance, only the apex cases are worth it.

**4. A certificate for each section curve.** Store with each interval whether the test of 1.4 is proved for all t. Booleans, meshes and `check` could then rely on it, and the audit could test the certificate and not sample the curve. *First experiment:* count how many intervals of the 88 parts pass without a new node. If it is below about 90 %, the nodes are placed badly.

**5. Counting as an audit.** The bounds of 1.7 are free: 2 ovals for two quadrics, 2 for a plane or ball with a torus, 6 for another quadric with a torus. Every ruling that both surfaces share must appear as a line. For two quadrics the type can be computed from the signs of the characteristic polynomial, independent of the solver. *Why it matters:* the wrong solid of 3.1 passed `check`, `audit` and the volume laws. A count of parts and lines from the pencil would have caught it. *First experiment:* run it over the random booleans. If rounding makes it disagree more than once in a million pairs, it needs a tolerance of its own, and then it is no judge.
