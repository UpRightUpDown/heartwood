# Blends, offsets, sweeps and direct edits

Research note, December 2026. It covers the operations beyond booleans, at a level meant to be coded from.

The theory of this area is in [note 12](12-theory-offsets.md), and that of the fits along a path in [note 11](11-theory-splines.md). Where this note was wrong, it has been corrected from them.

What was read. The Parasolid v12 functional description, the OCCT modelling guide, two open Rust blend designs ([solidcore](https://github.com/tangency-labs/solidcore/blob/main/docs/generic-blend.md) and [ogeom ADR 0001](https://github.com/gilbertorconde/ogeom-rs/blob/main/docs/adr/0001-blend-architecture.md)), the patents and the frame paper were read directly. No free full text turned up for [Vida, Martin and Várady](https://eprints.sztaki.hu/682/), Braid's "Non-local blending of boundary models", [Várady and Hoffmann](https://eprints.sztaki.hu/1756/), Choi and Ju, or Stroud's book. What this note says about them comes from abstracts and from papers that cite them. Searches for 2024 to 2026 papers found work on recognising fillets, but no new way to build them.

Formulas marked (checked) were tested numerically on random inputs for this note and held to rounding. Formulas without a source or that mark are derived here and still need a test.

## Conventions

- `n1`, `n2` are outward unit normals of the faces. A plane is `n·x = d`.
- `σ = +1` at a concave edge: the blend adds material and the ball sits in the void. `σ = -1` at a convex edge: the blend removes material and the ball sits in the solid.
- `τ = +1` when a curved face's outward normal points away from its axis or centre (a boss), `τ = -1` for a bore.
- The ball centre is `m = S_i + σ r n_i` on both faces. The contact points are `m - σ r n_i`.
- The offset radius of a cylinder or sphere of radius `R` is `R* = R + σ τ r`. It must be positive. At zero the ball fills the bore and the spine collapses.

## 1. Analytic fillets

Rule that covers most rows: offset both faces by `σ r`, intersect the offsets, and take the tube of radius `r` around the result. A line spine gives a cylinder and a circle spine gives a torus.

| Faces | Spine | Blend face | Contact curves |
|---|---|---|---|
| Plane, plane | Line along `n1×n2` through `p0` (below) | Cylinder `r` | Lines, `r tan(φ/2)` from the edge, `φ = acos(n1·n2)` |
| Plane, cylinder with axis in the plane's direction | Lines at height `σr`, lateral `±sqrt(R*² - (σr - h)²)`, `h` = signed height of the axis | Cylinder `r` | Lines |
| Plane, cylinder with axis square to it | Circle `R*` at height `σr` | Torus, major `R*`, minor `r` | Circle `R*` on the plane, circle `R` on the cylinder |
| Plane, coaxial cone | Circle, radius below | Torus | Circles |
| Plane, sphere | Circle `sqrt(A² - (σr - c)²)`, `A = R*`, `c` = signed height of the centre | Torus | Circles |
| Sphere, sphere | Circle about the centre line at `x = (D² + A² - B²)/(2D)`, radius `sqrt(A² - x²)` | Torus | Circles |
| Sphere, cylinder through its centre | Circle `Rc*` at height `±sqrt(A² - Rc*²)` | Torus | Circles |
| Parallel cylinders | Lines, from the same `x` and `sqrt(A² - x²)` in the section plane | Cylinder `r` | Lines |
| Any two coaxial surfaces of revolution (cone and cone, cone and sphere, torus and cylinder) | Offset both profiles in the half plane and intersect them | Torus | Circles |
| Plane, cylinder at an angle | Ellipse with semi-axes `R*` and `R*/abs(cos γ)`, `γ` between plane normal and axis | Canal on an ellipse | Marched, or closed form in the ellipse angle |
| Plane, cone at an angle | Conic | Canal on a conic | As above |
| Crossing cylinders with `R1* = R2*` | Two ellipses in the bisector planes, semi-axes `R*` and `R*/sin(ω/2)` or `R*/cos(ω/2)`, `ω` between the axes | Canal on an ellipse | As above |
| Other quadric pairs | Space quartic | Canal, traced (section 2) | Traced |

Every row that gives an explicit formula is checked. In plane/plane, with `k = n1·n2` and `e_i = d_i + σr`:

`p0 = ((e1 - k e2) n1 + (e2 - k e1) n2) / (1 - k²)`

For the cone, put the plane at `z = 0` with normal `s·ẑ`. Let the cone have radius `R0 + z tan α` and outward normal `τ(cos α, -sin α)` in `(ρ, z)`. Then (checked):

- major radius `M = R0 + σ s r tan α + σ τ r / cos α`, centre height `σ s r`
- contact on the plane: circle of radius `M`
- contact on the cone: radius `M - σ τ r cos α`, height `σ s r + σ τ r sin α`

The cylinder row is `α = 0`. The four sign cases are the ones to test: boss top rim `R - r`, boss foot `R + r`, bore rim `R + r`, pocket floor `R - r`. A major radius below `r` is fine when the used arc faces away from the axis, so test the arc and not the whole torus.

Two root choices matter. Take the spine branch nearest the edge, on the side given by `σ`. Then take the arc between contacts that faces the edge.

The last four rows are not tori or cylinders, but several still have exact rational forms. solidcore, citing [Dahl and Krasauskas](https://doi.org/10.1016/j.cagd.2012.06.008), lists plane/cone at any angle as bidegree (4, 2), and pairs of natural quadrics up to (12, 2). Those degrees are too high to be useful. Store the definition and a bounded cubic net instead.

### Chamfers

An offset chamfer uses the same spine with ranges `r1`, `r2` and joins the contacts with a chord. Parasolid [defines chamfers this way](http://www.q-solid.com/Parasolid_Docs/chapters/fd_chap.30.html), so the width shrinks as the faces open. A setback chamfer measures the given distance along each face from the edge. Between planes both give a plane. Make setback the default and keep both as named kinds.

### Vertex blends

**Three edges, one convexity, equal radii.** Solve the 3×3 system `n_i · m = d_i + σ r`. The patch is the spherical triangle of radius `r` about `m` with corners `m - σ r n_i` (checked). On a box it is one octant. Use a trimmed analytic sphere, not a degenerate NURBS patch.

**One edge of radius `R`, two of radius `r`.** Take planar walls square to the face shared by the two equal edges. Blend the `R` edge first, then run the two equal edges and the new arc as one tangent chain. The corner is a torus segment with minor radius `r` and major radius (checked):

- `R - r` when all three edges have one convexity and `R > r`
- `R + r` when the `R` edge has the opposite convexity, for any `R`

The first case with `R = r` is the sphere. This one rule covers box corners, L-bracket inner corners, boss feet and pocket corners. If the walls are not square to the shared face, the spine is the ellipse where the offset plane cuts the cylinder of radius `R ± r`. If `R < r` with one convexity, build the two equal rounds first. They meet in an elliptical mitre, and the smaller round then runs up along that mitre.

**Three different radii.** Either roll in sequence, largest radius first, or use a setback patch. For mixed convexity with no equal pair, use the setback patch.

**Setback patch.** Each strip stops at a distance `s_i` from the vertex. The hole then has `2n` sides, alternating strip end sections and curves on the faces ([Várady and Rockwood 1997](https://doi.org/10.1016/S0010-4485(96)00070-X)). solidcore notes that a plain central split of this hole has incompatible twists at 6, 8 and 10 sides and that the setback split does not. Its default is `s = max(1.5 r, s_min + 0.25 r)`, where `s_min` is where the contact lines cross.

**Chamfer corners.** On each face, intersect the two setback lines to get one point per face. Three points always lie in a plane, so a three-edge corner is a flat triangle. With four or more points, use a plane if they are coplanar, otherwise a patch.

Order matters in general. Morphological opening rounds what is convex and closing fills what is concave ([Rossignac and Requicha](https://faculty.cc.gatech.edu/~jarek/papers/Offsets.pdf)), and the two do not commute. A round of chosen edges is not the opening. It lies between the opening and the body, under conditions that [note 12](12-theory-offsets.md) states. For one radius and one convexity the order does not matter. For several radii, or at a corner that bends both ways, it does. Fix the order by a rule on size and convexity, never by selection order.

## 2. General rolling ball

### Station system

Use a leader curve `E(τ)` with tangent `T(τ)`, normally the edge. Unknowns are `u1, v1, u2, v2`:

```
F1..3 = [S1 + σ r(τ) n1] - [S2 + σ r(τ) n2] = 0
F4    = T(τ) · (S1 + σ r(τ) n1 - E(τ))      = 0
```

The first two Jacobian columns are `∂u S1 + σ r ∂u n1` and `∂v S1 + σ r ∂v n1`. The last two carry a minus sign for face 2. The whole matrix is singular in three cases: an offset folds, the offsets are tangent, or the spine is square to `T`. Report each by kind.

For the predictor, use the spine tangent. With constant radius `m' ∥ n1 × n2`. With a radius law, `m'` satisfies `n_i · m' = σ r'` and `T · m' = 1 - (m - E) · T'` when `E` runs at unit speed. The foot rates come from `[∂u S_i + σ r ∂u n_i, ∂v S_i + σ r ∂v n_i](u', v') = m' - σ r' n_i`.

```
trace(edge, r):
  start at the middle of the edge, not at a vertex
  seed: closed form of the two tangent planes at that point
  march both ways, past the ends:
    predict with a cubic from the last two stations and their tangents
    Newton on F, at most 5 steps, halve the step if it does not contract
    set the step from the fit bound below
    between stations look for sign changes of:
      each contact against each trim curve of its face        -> transfer, overflow or end
      det(I - σ r W_i), W_i = shape operator of face i        -> fold
      distance between the two contacts                       -> blend closes up
    solve each event as its own small system, never by marching into it
```

Near vertices the feet may leave the trimmed face, so start in the middle and march on the untrimmed carriers. Parasolid's documentation says a B-surface's offset is bounded, so [the spine can be too short](http://www.q-solid.com/Parasolid_Docs/chapters/fd_chap.33.html). Carriers therefore need a defined extension: analytic surfaces are unbounded, and NURBS get a curvature-continuous extension by at least `2r`.

Where the last face is tangent to a contact curve, marching into the end point fails because the normals agree there. Solve that point directly as contact curve against seam, and build the end curve outward from it.

### Validity

1. No fold: `1 - σ r κ > 0` for both principal curvatures of each face at its contact, with `κ` signed so that a face curving towards the ball is positive.
2. No self-overlap along the spine: `1 - r κ_s (e · N) > 0` for every direction `e` in the used arc. `κ_s` and `N` are the spine's curvature and normal. This expression is affine in the section plane. So it is enough that it is positive at three points: both contacts, and the point where the tangents at the contacts meet. On a whole piece these are three functions of one variable, and Bernstein bounds decide their signs without samples.
3. For a radius law, the envelope exists only where `|r'| < |m'|`.
4. No other face enters the ball between its contacts. Use a tree query with the swept boxes.

### Exact sections

The touch circle of a variable round is not a great circle. Its centre is `c = m - r r' m'/|m'|²`, its radius is `ρ = r sqrt(1 - r'²/|m'|²)`, and its plane is square to `m'` (checked against a cone). Sweeping great circles is wrong wherever `r' ≠ 0`. ACIS exposes both as an [envelope or snapshot option](http://www-isl.ece.arizona.edu/ACIS-docs/PDF/BLND/01CMP.PDF). Build only the envelope.

With unit vectors `a`, `b` from `c` to the contacts, the arc is a rational quadratic (checked):

```
P0 = c + ρ a,  P1 = c + ρ (a + b)/(1 + a·b),  P2 = c + ρ b
w0 = w2 = 1,   w1 = sqrt((1 + a·b)/2)
```

Split the arc in two above 120 degrees. For a conic section keep `P0`, `P2`, take `P1` where the tangent lines meet, and set `w1 = rho/(1 - rho)`, so `rho = 0.5` is a parabola.

For G2, blend two curves lying on the faces, following Hartmann as described by solidcore, with `f(t) = (1-t)³ / ((1-t)³ + t³)`. The first two derivatives of `f` vanish at both ends. A G2 section is a different shape from the ball, so it needs a fullness value. Picking the value that removes the same area as the circle is a good default.

### Approximating the canal with a bound

Keep the section exact across and fit only along the spine. In homogeneous coordinates the surface is three rows, `Q_i(u) = (w_i (P_i - c0), w_i)`, with `c0` the centre of the current span. Fit each row with pieces of degree 7: position and first derivative at both ends and four inner points. For a full turn of a ball of radius 2 between crossed cylinders of radius 20 and 8, at a tolerance of 1e-7, this needs about 10 pieces where cubic Hermite pieces need 151. Fewer pieces also make a later cut through the face faster ([note 11](11-theory-splines.md)). The bound below is the one for cubic Hermite pieces. Note 11 has the one for degree 7, and the rest of this section holds for both. For span length `h`, each cubic row error satisfies `|δ| <= h⁴/384 · max|Q_i''''|`. The Bernstein weights are a convex combination, so the surface error is bounded by

`ε <= (max_i |δP_i| + D · max_i |δw_i|) / min_i w̃_i`

Here `δP_i` and `δw_i` are the space and weight parts of the row error, `w̃` are the fitted weights and `D` is the largest distance from `c0` to a point of the true span. Sampling estimates the fourth derivative. A proof needs an interval enclosure of it. A test canal gave radius errors of 4.8e-3, 2.9e-4 and 2.0e-5 for 4, 8 and 16 spans, which is the expected factor of 16.

[geomsolver](https://github.com/bmander/geomsolver/pull/1048) moved from a uniform fit to exact sections, and one net went from 257×65 to 143×3 poles while STEP output fell from 112.4 MB to 10.2 MB.

Store the face as its definition: both supports by value, `σ`, radius law, leader, station seeds, net and `ε`. Solve final intersections on the definition by Newton and use the net for boxes, seeds and display. Parasolid also returns [two surfaces, two radii and a spine](http://www.q-solid.com/Parasolid_Docs/chapters/fd_chap.30.html) for a blend surface, and turns blends into cylinders and tori when it can.

### Face-face blends

These need no common edge. Seed the spine by intersecting the two offset face sets, then trace as above with the leader replaced by the spine itself or a user curve. A disc blend uses planes square to a given curve, where a rolling ball uses planes square to the spine. Hold lines replace the radius with an unknown: add `r` to the unknowns and the condition that contact 1 lies on the hold curve.

## 3. Putting the blend into the model

### Direct splice

```
blend(body, request):
  0 sort by stable keys; group tangent edges into chains; give each blended vertex a class
  1 trace every chain on the ORIGINAL body, extended past both ends
  2 on each face, intersect neighbouring contact curves with each other
    and with the unblended edges, giving one corner point per (face, vertex)
  3 classify chain ends: end face, tangent end, join, corner, overflow
  4 check that contact curves do not cross, that every trimmed face keeps
    a valid outer loop, and that no unrelated face is inside a swept ball
  5 build corner patches from the known boundary curves
  6 build the new faces, edges and vertices once, by known adjacency
  7 check the body, then swap it in
```

Every chain reads the original body, so order cannot matter. The new topology is known before any surface is fitted, so nothing is matched by tolerance.

**End caps.** At a three-edge vertex with one blended edge, intersect the blend with the third face `E`. If `E` does not reach, extend its carrier. At a vertex with more edges the blend may cross several faces. Walk the end curve from one contact to the other: intersect the blend with the current face, find where that curve leaves the face, step over that edge and repeat. HP's expired [US6133922](https://patents.google.com/patent/US6133922A/en) describes this walk.

**Swallowed edges.** While a contact curve misses an edge at the end vertex, delete that edge, move to the next one and retry. HP's expired [US5615317](https://patents.google.com/patent/US5615317A/en) describes it. A face is swallowed when its trimmed outer loop has no positive area left. Remove it and let its neighbours meet.

**Tangent chains.** Two strips that meet at a smooth vertex share one exact section, so solve the vertex station once. If the faces differ from tangent by a small angle `a`, the two ball sections are about `2 r tan(a/2)` apart. Accept that as a tolerant edge below the model tolerance, otherwise treat the vertex as a corner. When the user asks for one edge of a chain, extend to the chain by default and allow opting out.

### Overflow

Overflow happens when a contact leaves its face before the blend ends. Parasolid [documents three main answers](http://www.q-solid.com/Parasolid_Docs/chapters/fd_chap.32.html) and tries them in this order:

| Kind | Geometry | Default use |
|---|---|---|
| Smooth | The ball rolls on to the next face; restart the trace with that support | The crossed edge is smooth and of opposite convexity |
| Cliff | The ball touches the edge itself; replace `S2 + σ r n2 = m` with `abs(m - C(t)) = r` and `C'(t)·(m - C(t)) = 0` | Sharp edge of opposite convexity, inside the blend's length |
| Notch | The blend keeps its shape and is trimmed by the next faces, extended | Same convexity, or a sharp edge at the blend's end |

A cliff becomes unstable as the radius grows, and Parasolid then falls back to notch. A cliff contact is valid only while `m - C(t)` lies between the normals of the two faces at that edge. That gives the exact point of the switch.

### Blend as a boolean

The other way is to build a closed tool per chain: the blend face, the two face pieces between edge and contact, and two caps. Subtract it at convex edges and add it at concave ones.

| | Splice | Tool body and boolean |
|---|---|---|
| Contact curves | Known, stored once | Found again as tangent intersections, the worst case for a boolean |
| Topology | Known in advance | Discovered |
| Remote features under the blend | Must be refused or handled | Handled for free |
| Corners | One construction for all edges | Tools overlap and share faces |
| Cost | Local | Depends on the boolean's locality |
| Failure | Detected in steps 2 to 4 | May appear as a wrong body |

The ogeom design also keeps one boolean only for non-local blends. Its older design applied edges one at a time from a catalogue of cases, and [issue 902](https://github.com/gilbertorconde/ogeom-rs/issues/902) reports about 51,600 lines, 820 refusal sites, and wrong solids that passed the checker.

Recommendation: splice by default. Use the boolean when step 4 finds an unrelated face inside the swept ball. In that case pass the contact curves to the boolean as already known tangent intersections with their pcurves, so it never searches for them.

## 4. Offsets, shells, drafts and face edits

### One solver for all of them

Offset, draft, move face, replace face and delete face all change some carrier surfaces and then need the same thing: edges and vertices recomputed from carriers. Parasolid exposes this as [one call](http://www.q-solid.com/Parasolid_Docs/chapters/fd_chap.24.html) taking a mix of offset, taper, transform, replace and re-blend. Its reason is that one-at-a-time edits can pass through invalid bodies.

```
retarget(body, face -> new carrier):
  for each vertex: solve f_i(x) = 0 over its carriers, from the old position,
                   by least-norm Gauss-Newton (x += J⁺ (-f))
  for each edge:   intersect its two carriers, take the branch nearest the old edge
  find collapses (below); if there are none, reuse the old topology
  else change the topology at the first one and continue
```

For tangent carriers `J` loses rank. Treat the pair as one row, and take the edge from the tangency condition instead of an intersection. [brepkit](https://github.com/andymai/brepkit/pull/1844) uses this scheme for analytic solids. It reports volumes within 5e-16 of closed form.

A vertex with four or more faces may have no common point after the change. Then it splits into two or more vertices joined by new edges. Detect it by a residual above tolerance, and choose the split by intersecting carriers in adjacent triples and keeping the arrangement whose new edges have positive length.

### Offset carriers

Plane, cylinder, cone, sphere and torus offset to their own kind. A cone's apex moves along its axis by `d / sin α`. A blend offsets to a blend with the same spine and radius `r - σ d`, where `d` is the outward offset. Any other surface is a procedural offset with the same parameters, and its positions and normals are exact.

### When topology changes

For planar bodies with per-face distances `δ_i`, a vertex moves at velocity `w`, with `n_i · w = δ_i`. An edge of length `L` and direction `e` from vertex `a` to `b` collapses at scale

`t* = -L / (e · (w_b - w_a))`, when `t* > 0`

Take the smallest `t*` and change the topology there, as in a straight skeleton. For curved bodies, find vanishing radii of offset cylinders, tori and blends, and the values where an edge has the length zero. A change of sign between start and end is not enough, because the length of an edge beside an arc can fall below zero and come back. For walls over lines and arcs an edge vanishes at no more than two values, the roots of one quadratic ([note 12](12-theory-offsets.md)). [Zou and Feng](https://arxiv.org/abs/1906.08455) use the same idea for direct edits of quadric models: infer which event must have happened, solve for its parameter, then fix the model at that value.

Collapse tests are local. Two distant walls can still pass through each other, so a face against face check is always needed. A cheap first filter compares the box tree distance between non-adjacent faces with the sum of the ways that both can go. That sum is `2 max|d|` only where all corners in the direction of the move are cut off or rounded. With sharp corners, a corner at a concave edge moves by `|d| / sin(θ/2)`, where `θ` is the angle of the empty space at the edge. A web of 3 under a groove of 60 degrees falls apart at `d = 1`, not at 1.5.

### Shell and thicken

An offset has two meanings. The true one is the set of points at a distance of at least `t` from the outside. The sharp one moves every face by `t` and lets neighbours meet again. They differ behind concave edges, where the sharp wall is thicker, and they fall apart at different values of `t`. Heartwood builds the sharp one, which is never thinner than asked ([note 12](12-theory-offsets.md)).

With thickness `t` inward and open faces `O`:

`shell(B) = B - offset(B, -t on closed faces, +δ on O)`

Any `δ > 0` works, and it avoids coplanar faces in the subtraction. The direct way builds the inner skin by `retarget`, reverses it, and replaces each open face by a ring between its old and new loops. If an open face is tangent to its neighbour, that ring has no width, so side faces must be made. Parasolid calls this a [tangent pierce face](http://www.q-solid.com/Parasolid_Docs/chapters/fd_chap.20.html) and has the option off by default.

Rounded edges under an inward offset `t`:

- A convex round of radius `ρ > t` becomes `ρ - t`.
- A convex round with `ρ <= t` disappears, and its two neighbours are extended to a sharp edge. This is the correct result of eroding by a ball, not a failure.
- A concave fillet becomes `ρ + t`.

For outward offsets, sharp convex edges can be extended or rounded with a tube of radius `t` and spheres at vertices. Offer both. Extended is the usual choice for shells.

Smooth faces with curvature above `1/t` fold only in part. Trace the curve where `1 - t κ = 0`, find the self-intersection around it, and trim there. Parasolid [offers this as "accurate"](http://www.q-solid.com/Parasolid_Docs/chapters/fd_chap.20.html), and also an "approximate" mode that replaces the folded zone with a smooth patch.

Use the boolean formulation when a global collision is found, when a face disappears and its neighbours are not adjacent afterwards, or when the inner skin splits into several voids. Use the direct solve otherwise.

### Draft

For pull direction `p` and angle `α`, a planar wall with normal `n ⊥ p` gets the normal `n' = n cos α + p sin α`, and passes through the line where the old wall meets the neutral plane. A coaxial cylinder becomes a cone. For a general wall with neutral curve `c(s)` in a plane square to `p`, and `ν(s)` its outward normal in that plane:

`S(s, h) = c(s) + h (p - ν(s) tan α)` (ruling direction checked)

This is exact for lines and circles. Otherwise fit it. The section at height `h` is the offset of `c` by `-h tan α`, so the wall folds where the offset curve does. For a non-planar parting curve solve `n'·c' = 0`, `n'·p = sin α`, `|n'| = 1`. No solution exists where the part of `p` square to `c'` is shorter than `sin α`; report that point. Then run `retarget`.

### Delete face and heal

Remove the faces, then for each edge around the hole extend the face outside it. Walk the hole's boundary as a cyclic list of carriers and intersect neighbours in the list. If all faces meet at a point or along a chain of positive edges, close it. Otherwise try each reduced list, dropping carriers whose edge would be negative. Prefer the candidate that changes the fewest faces, and refuse when two are equally good.

Delete blends newest first, and store for each blend which edge it replaced. Parasolid notes that its blend delete works on more cases than plain face delete because it [uses what blending did to the topology](http://www.q-solid.com/Parasolid_Docs/chapters/fd_chap.30.html).

Direct edits that change topology are where existing products fail. On 100 random edits without topology change, [Zou, Feng and Gao](https://arxiv.org/abs/2301.02999) measured 94% success for NX, 96% for SpaceClaim and 96% for their method. On 100 edits with topology change they measured 76%, 84% and 93%.

## 5. Sweeps and lofts

### Frames

Use rotation minimising frames, computed by double reflection ([Wang and others 2008](https://doi.org/10.1145/1330511.1330513)). Given `x_i`, `t_i`, `r_i` and the next `x`, `t`:

```
v1 = x[i+1] - x[i];   c1 = v1·v1
rL = r[i] - (2/c1)(v1·r[i]) v1
tL = t[i] - (2/c1)(v1·t[i]) v1
v2 = t[i+1] - tL;     c2 = v2·v2
r[i+1] = rL - (2/c2)(v2·rL) v2       (if c2 = 0 then rL)
```

The global error is fourth order. On a helix the error fell by a factor of 16.0 at each halving (checked). Unlike the Frenet frame it needs no curvature, so straight segments and inflections are safe.

On a closed path the frame returns turned by an angle `Φ`. Spread `-Φ s/L` along the path. At a sharp corner, reflect the frame in the bisector plane and cut both sides on that plane (a mitre), or insert a revolved segment.

### Construction

`S(u, v) = X(v) + R(v) C(u)`

Choose the exact case first: a line path gives an extrusion, a circular arc a revolution, and fixed orientation a sum surface, which is rational if both curves are. A circle swept along any path is a constant radius canal and uses section 2. Everything else is fitted.

With a rotation minimising frame, `S_v = |X'| (1 - κ (q·N)) t`, where `q = R C(u)` and `N` is the path's principal normal. So the sweep is locally valid exactly when `κ(v) · max_u(q·N) < 1`. Test it from the profile's support function before building anything, and return the station and the largest allowed scale. Global self-intersection needs a face pair check. For a round profile one formula gives the largest radius that works, with bends, other strands and ends included ([note 12](12-theory-offsets.md)). Sweeping a whole solid is an envelope problem, treated by [Adsul, Machchhar and Sohoni](https://arxiv.org/abs/1404.0119).

Fit along the path with the same rows of degree 7 as the canal. No volume can show a wrong frame, so test the place of the last section. Each profile control point traces a curve `X + R C_i`, the profile weights stay constant along `v`, and the row bound of section 2 applies with `δw = 0`. So the fit along the path is polynomial and the profile stays rational. Do not convert circles in a profile to polynomials.

### Guide rails

For each station find the rail point in the plane square to the path: `X'(v)·(G(w) - X(v)) = 0`. Require `w` to increase with `v`. The section's x axis points at `G(w)`, and the scale is `|G(w) - X(v)|` over its starting value. This fails when the rail crosses the path or turns back against the plane. Check both before fitting. With two rails, offer uniform scale and scale in the rail direction only.

### Lofts

1. Split all sections at matching vertices. If counts differ, match by arc length and insert vertices, but report it.
2. Bring all sections to one degree and knot vector. Merging knots of `K` sections with `k` knots each may give `K k` knots, so when sections come from fits, refit them within tolerance to a shared knot vector first.
3. Choose parameters `v_k` from average chord lengths, and interpolate each column of control points with a C2 cubic with end tangent conditions.
4. If all sections share the same weights, interpolate only the positions. If they differ, interpolated weights can reach zero, so convert those sections to polynomials within tolerance.
5. Recognise special results first: two parallel lines give a plane, two coaxial circles a cone or cylinder.
6. Check normals over each patch by bounding `S_u × S_v`, and check face pairs.

Parasolid requires [aligned start vertices and one orientation](http://www.q-solid.com/Parasolid_Docs/chapters/fd_chap.28.html). Choosing the start vertex that minimises total squared distance between consecutive sections avoids most twisted lofts.

## 6. What users see fail, and what to do

| Symptom | Cause | Heartwood's answer |
|---|---|---|
| Fillet works at one radius and fails just above it. OCCT users report [1 mm working and anything above 2 mm failing](https://dev.opencascade.org/content/fillet-api-problem) | Overflow, fold or lost room, returned as "not done" | Name the event and the largest radius, from the event's own equation |
| Result depends on edge order | Each edge edits the body the next one reads | Trace all chains on the original body |
| Corner of mixed convexity refused | A catalogue of vertex types. Parasolid v12 [allows two of three edges only with one convexity](http://www.q-solid.com/Parasolid_Docs/chapters/fd_chap.30.html) | Torus rule, then setback patch |
| Wrong solid passes the checker | The checker tests topology but not position | Test that new faces lie within the swept ball region |
| Fillet geometry is off. geomsolver [measured OCCT rolled fillets](https://github.com/bmander/geomsolver/pull/85) 0.33% and 0.8% from an independent integral. This is one project's result | Approximation without a bound | Exact sections and a stored `ε` |
| Shell fails where thickness exceeds the smallest radius, the reason [SOLIDWORKS help gives](https://help.solidworks.com/2019/english/SolidWorks/sldworks/hide_shell_model_fail.htm) | The offset face inverts | Delete the face and extend its neighbours |
| Gaps after an offset. OCCT's simple offset [averages edge ends for each vertex and grows tolerances](https://dev.opencascade.org/doc/overview/html/occt_user_guides__modeling_algos.html) | Vertices are not solved | Solve vertices on carriers |
| Files balloon after filleting | Uniform nets | Three poles across, fitted along |

### Patents

Status below is what Google Patents showed in December 2026. It is not legal advice.

- Expired or lapsed: the two HP patents in section 3, Autodesk's [US5774359](https://patents.google.com/patent/US5774359A/en) on fillets extended past surface boundaries, Ricoh's US5345546, [US7236168](https://patents.google.com/patent/US7236168B2/en) on removing blends (June 2025), and Siemens' [US8326583](https://patents.google.com/patent/US8326583B2/en) on blend recognition (fee lapsed).
- In force, so read the claims before building something close: Siemens [US8983802](https://patents.google.com/patent/US8983802B2/en), re-blending notches by keeping the removed faces in a construction body, to December 2031. Siemens [US8896597](https://patents.google.com/patent/US8896597B2/en), modifying geometric relationships in a solid, to May 2032. Siemens [US9235659](https://patents.google.com/patent/US9235659B2/en), local behaviour in a variational system, to July 2034. Siemens [US11361116](https://patents.google.com/patent/US11361116B2/en), blends on pocket walls and bosses in a predefined order, to June 2038. Dassault [US8421798](https://patents.google.com/patent/US8421798B2/en), splitting a model by convex and concave edges to order the rounding, to July 2030.

The Dassault patent is closest to the design here. The splice does not split the model recursively, but a lawyer should check the claims. This search was short and is not a clearance.

## What Heartwood should take from this

1. **Build `retarget` first.** Vertices by least-norm Newton on carriers, edges by carrier intersection, with tangent pairs handled. Offset, draft, move, replace and simple shell all use it. Test against closed-form volumes.
2. **Add carrier extension.** Every surface answers queries outside its trimmed area, with a stated continuity.
3. **Write the analytic fillet table** as one function: offset both faces, intersect, make a tube. Classify by the spine (line, circle, ellipse, other). Test all sign combinations.
4. **Write the splice with stable keys**, all chains read from the original body. Start with planar chamfers, which need only 3×3 solves, then cylinders with sphere corners.
5. **Add the torus corner rule** (`R - r`, `R + r`) and elliptical mitres.
6. **Add overflow** in Parasolid's order: smooth, cliff, notch. Make the choice an option.
7. **Add the traced canal**: 4×4 station Newton, events solved as their own systems, exact rational sections, rows of degree 7 with a stored bound, and the face kept as its definition.
8. **Return a reason and a size with every refusal**: event kind, entity, and the largest value that fits.
9. **Add collapse events to `retarget`**, then shell with vanishing rounds, tangent pierce faces and the boolean fallback for global collisions.
10. **Add sweeps**: exact cases, double reflection frames, the `κ (q·N) < 1` test, mitres and one rail. Then lofts with shared knots and start vertex matching.
11. **Add setback patches**, radius laws (envelope only), conic and G2 sections, face-face and hold lines.
12. **Add delete and heal** with the reduced carrier list, and store blend history so blends can be removed and rebuilt.

Keep one set of tests across all of this. Every request must give the same solid for every edge order. Compare full rounding of convex parts with a sampled opening by a ball. Sweep the radius through every event value, and test just below, at and just above it.

## Ideas beyond the literature worth trying

1. **Radius as a continuous parameter.** Find all events in `r` once, as a sorted list. The user interface can then show which radii work and what changes at each, and dragging the radius reuses the topology between events.
2. **One event engine for offset distance, radius, draft angle and push-pull.** All four are a one-parameter family of carriers with vertices solved on them. Only the event equations differ.
3. **Pass known tangent contacts into the boolean** as facts with pcurves and a proof. That removes the main objection to tool bodies.
4. **Run both methods in tests.** Splice and boolean are independent enough that comparing volume and face counts on random parts would find errors in each.
5. **Use float stations with an interval check afterwards.** Trace in plain doubles, then prove each span has one root with a Krawczyk test. Refine only spans that fail.
6. **Choose the corner by fairness.** Where both a sequential rolling corner and a setback patch are valid, build both and compare bending energy, then show the other as an option.
7. **Shell by distance bound first.** Before offsetting, compute a lower bound on local wall thickness from the face tree. If it exceeds the sum of the ways that faces and corners go, distant faces cannot collide, so the direct solve needs only the local collapse tests. The sum is `2t` for a true offset. For a sharp one, a corner at a concave edge goes `t / sin(θ/2)`.
