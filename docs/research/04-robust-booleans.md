# Arrangements and booleans that cannot produce an open body

Research note 04, December 2026.

The theory of this area is in [note 08](08-theory-solids.md) (when faces bound a solid, and laws to test booleans with) and [note 09](09-theory-tolerances.md) (what a tolerance can promise). Where this note was wrong, it has been corrected from them.

## What was read

Read closely: [Smith's thesis](https://www.cl.cam.ac.uk/techreports/UCAM-CL-TR-766.pdf) (chapter 4 and section 9.2.4), [Jackson 1995](https://ftp1.cs.wisc.edu/pub/users/prem/jackson-SM-95.pdf), [EMBER](https://www.graphics.rwth-aachen.de/media/papers/339/ember_exact_mesh_booleans_via_efficient_and_robust_local_arrangements.pdf), [Cherchi et al. 2022](https://arxiv.org/pdf/2205.14151), [Lévy 2024](https://arxiv.org/pdf/2405.12949), [ESOLID](http://gamma.cs.unc.edu/ESOLID/keyser02.pdf), [Hoffmann, Hopcroft and Karasick](https://www.cs.purdue.edu/cgvlab/www/resources/papers/Hoffmann-IEEE-1989-Robust_set_operations_on_polyhedral_solids.pdf), the [Manifold wiki](https://github.com/elalish/manifold/wiki/Manifold-Library).

Seen only in part: the Smith and Dodgson journal paper is paywalled, but the thesis repeats and corrects it. For the [2025 hybrid B-rep paper](https://wangbolun300.github.io/publication/2025brepboolean/) only the abstract and [slides](https://yangjieyin.github.io/homepage/SIG2025/SIG25_slides.pdf) were available. For Hu and Patrikalakis we read the [follow-up by Sakkalis et al.](https://ftp1.cs.wisc.edu/pub/users/prem/Sakkalis-Shen-Patrikalakis-2001-draft-GM.pdf), and for Zhou et al. the [talk slides](https://www.cs.columbia.edu/cg/mesh-arrangements/mesh-arrangements-siggraph.pdf).

Statements marked "ours" are derived here. We did not find them in these papers.

## Verdict on the working idea

The core is right, with seven corrections:

1. The laws prove that the output is closed. They do not prove that it is geometrically right. A pair of missed roots passes every law.
2. The edge law is a test only when w(v0) and w(v1) come from different evidence than the crossings. If w is propagated along edges, the law is a tautology on the spanning tree and a test only on the remaining edges.
3. Pairing end events per face is ambiguous when a face pair has more than one branch. Pair them by order along the shared carrier curve.
4. "Decided once per carrier pair" fails for splines that coincide on part of their domain, and for planes that agree over 10 mm but not over 10 m. Decide per carrier pair and region.
5. Branches can also end at singular points of the surface/surface curve. Two equal crossing cylinders meet in two ellipses that cross at two points, and those points are not edge/face events.
6. vol(A)+vol(B)=vol(A∪B)+vol(A∩B) cannot detect a misclassified face when both results come from one arrangement. It holds for random labels.
7. "Never emit an invalid body" needs a third outcome besides success and a larger tolerance: a typed refusal that leaves the inputs untouched.

## 1. Smith's guarantee and its curved form

### What Smith proves

Smith defines integers X(a,b) for cells a of A and b of B by the sum of their dimensions. At level 3 these are X(v,B), the winding number of vertex v in B; X(e,f), the signed crossing of an edge and a facet; and their mirror images. Each X is a signed sum of "shadow" values S one level down. S(a,b) equals X(a,b) if b lies beyond a in the next coordinate, and 0 otherwise. Ties always go to B, which is a simple symbolic perturbation.

The guarantee is that topologically valid inputs give a topologically valid output, whatever the rounding errors. Valid here means that each half-edge direction P to Q occurs as often as Q to P. It does not mean manifold, free of self-intersection, or correctly oriented.

Theorem 1 says that the interpolation never divides by zero. Theorems 2 to 4 say that output edges have equal starts and ends, facet boundaries are closed, and half-edges match. [Sugihara et al.](https://ftp1.cs.wisc.edu/pub/users/prem/for-prem/sugihara-algorithmica-2000.pdf) give the general principle: combinatorial steps decide, and numbers only choose between consistent branches.

### The short proof (ours)

The formulas in Smith's table 4.1 say X = δS on the product complex A×B, where δ is the coboundary. Theorem 2 says δX = 0. That is δδ = 0, so it holds for any S. We checked this with 2,000 pairs of tetrahedra whose shadow values were random integers. All level 4 sums were zero.

So the guarantee comes from deriving every decision from one table S. A kernel that measures the X values independently loses the guarantee, but it gains something Smith does not have: δX = 0 becomes a test of the numerics.

### Curved edges and faces

Let A and B be closed oriented B-reps with curved cells, and let all contacts be transversal. For edge e and face f', let X(e,f') be the sum of the signs of all their crossings, +1 when e enters B.

```text
L1   for every edge e of A:       sum over f' of X(e,f') = w(v1,B) - w(v0,B)
L1'  the same for edges of B against A
L2   for every face pair (f,f'):  signed end events on boundary(f)
                                + signed end events on boundary(f') = 0
```

**Closure theorem (ours).** If L1, L1' and L2 hold, then the union, intersection and difference assembled by Smith's rules are closed, for any positions of the events.

The proof is Smith's theorems 2 to 4. They use only the integers and the fact that A and B are closed. L1 gives each kept edge equal starts and ends, and L2 does the same for each new edge. Each event vertex on a kept face is shared by one old edge and one new edge, or by two new edges, with opposite signs. Planarity, straightness and the limit of one crossing are never used. Smith doubted that a curved version was feasible (section 9.2.4), because surface, curve and vertex data can drift apart. Our answer is to let events and arcs define the topology, and to treat coordinates as evidence with an error bound.

Multiple crossings need order as well as sums:

```text
L1*  sort events along e; w(v0,B) + every partial sum lies in {0,1}
L2*  sort events along the carrier curve S∩S'; membership in f and in f'
     each alternates 0,1,0,1, starting from a tested sample
```

L2* also solves the branch pairing. The branches of (f,f') are the intersections of two interval sets on the carrier curve, which is a boolean in one dimension.

### How many of the checks are independent (ours)

Sum L2 over all faces f' of B. Each edge of B appears twice with opposite signs, so the crossing counts around every face f of A sum to zero. The crossing count is therefore a cocycle on the shell. If the faces are discs, it is the difference of vertex labels except on 2g independent cycles, where g is the genus. The minimum evidence per shell is L2 for all face pairs, 2g extra cycle checks, and one point classification. For a face with holes, add a bridge arc between its loops and count the crossings on it.

### Where the laws fail

| Error | Caught by |
|---|---|
| One root missed, or a sign wrong | L1 or L2 |
| Event on the wrong side of a trimming edge | L2 |
| Events in the wrong order | L1* and L2* |
| Two adjacent roots missed (near tangency) | Nothing. Needs a certified root count. |
| Closed intersection loop missed | Nothing. Needs a loop exclusion test. |
| Whole shell labelled inside instead of outside | Nothing. Needs one certified point test. |
| Output self-intersection from a badly placed curve | Nothing. Needs tolerance tube checks. |

### The form that survives coincidence (ours)

The laws above are undefined when an edge lies in a face. Merge first, and state the law on the merged complex K. Each fragment F of K carries integers μA(F) and μB(F), which say how often A and B use it and in which direction. Two coincident faces become one fragment with both numbers nonzero.

Label each side of each fragment with a pair (wA,wB). Crossing F changes the label by (μA,μB). At an edge of K, neighbouring fragments in radial order share the region between them, so the facing sides get equal labels. For a boolean with truth function g, fragment F gets the output coefficient

```text
c(F) = g(label behind F) - g(label in front of F)
```

Around any edge these coefficients telescope to zero, so the output is closed. This holds for every coincidence pattern and even for a wrong radial order, provided the labels are consistent. Consistency is tested by a union-find that stores label offsets: a contradiction shows up as a union whose offset disagrees. This is our main recommendation. The labels match those of Zhou et al., EMBER and Lévy. We add the closure argument and the contradiction test.

## 2. Coincidence

### What the literature does

- **Manifold** treats f64 values as exact and breaks exact ties by moving the first mesh along its normal: outward for a union, inward otherwise. Touching axis-aligned cubes then merge. It applies no tolerance in the boolean, so faces that are flush within 1e-12 but not equal leave slivers for a later clean-up.
- **EMBER** detects overlapping coplanar polygons and lets only the lowest index emit output. Lévy merges them and combines their operand sets. Both are exact.
- **[Simulation of Simplicity](https://arxiv.org/pdf/math/9410209)** needs constant-depth algebra, and its authors say the perturbation must sometimes be undone afterwards by merging. Jackson's objection is that perturbation creates small faces and removes coincidences that were probably intended.
- **Hoffmann et al.** say that floating point can show that two features are apart but never that they coincide. They accept coincidence only if it agrees with earlier decisions. Their vertex test is neither symmetric nor transitive.
- **Jackson (Parasolid)** gives each vertex a sphere and each edge a tube. The default tolerance was 5e-9 m. Vertex tolerance must be at least edge tolerance, which must be at least face tolerance. Tests use the sum of tolerances. If two entities collide, the tolerance grows and topology merges. Validity requires every connected piece of a tube/tube overlap to contain a common vertex.

### Non-transitivity

Chains (A near B, B near C, A not near C) come from merging by pairwise closeness. Use star clusters instead:

1. Sort carriers by a fixed key: tighter tolerance first, then analytic before spline, then age.
2. Join a carrier to the first leader within `tol` over the shared region. Otherwise it becomes a leader.
3. Compare only against leaders, never against members. Every member is then within `tol` of its leader, and no chain can grow.
4. Add cannot-link pairs: two carriers that bound a thin wall of the same input body never join. If B is near both sides of a thin wall, B joins the nearer one and the other relation stays "distinct".
5. Mark leaders between `tol` and `3 tol` apart as close, and intersect them at higher precision.

**"Within `tol`" has to hold over the whole faces, and not only over the region where they overlap.** Two planes that are `tol` apart over a region of radius r can be `tol` · L/r apart at the distance L. A pad of 2 mm on a plate of 1,000 mm that is tilted by 4e-8 rad agrees with it everywhere under the pad, and its plane is 400 tolerances off at the far edge of the plate. So two flat faces become one only if every edge of both lies within the tolerance of both planes. If not, they still count as coincident for the labels, and an edge stays between them (theorem D of [note 09](09-theory-tolerances.md)). A chain in which A is near B, B near C, and A not near C is refused.

Merging moves geometry. If plane P is replaced by a leader P' at distance d, a vertex on P moves by up to about d/sin θ, where θ is the smallest angle between the planes at that vertex. So keep each body's own carrier and store "S is represented by L within d". Record any residual as a local tolerance.

### Decision per configuration

| Configuration | Treatment |
|---|---|
| Coplanar faces | Same leader, if every edge of both faces lies within `tol` of both planes. Overlay both boundaries in 2D in the leader's parameters. |
| Shared cylinder, extent L | Same leader if axis offset + radius difference + L sin θ is at most `tol`. Overlay in (angle, height), with the seam as a label only. |
| Edge lying in a face | Follows by identity: one of the edge's two carriers is the face's leader. It becomes a curve in the 2D overlay, and X(e,f') is never asked. |
| Vertex on an edge or face | The vertex gains a carrier in its incidence set. All later tests on it are set lookups. |
| Line tangency, cylinder on plane | Closed form. Mark the curve `touch`. Labels do not change, so it creates no split unless imprinting is requested. |
| Point tangency | Isolated node of type `touch`. No arcs. |
| Curve that is tangent but crosses | Mark it `crossing`. Order the fragments around it by curvature, because the normals are parallel. |
| Partly coincident splines | Coincident region with its own boundary curves. Refuse at first. |

### Can perturbation and merging be combined?

Yes, in one order: merge first, then decide what is left. Perturbation may choose something that creates no geometry, such as a new direction for a ray that hits an edge. It must not decide an event, because that leaves a zero-width sliver. The label rule reproduces the useful part of Manifold's perturbation. Opposed flush faces in a union have the label 1 on both sides and vanish. Same-facing flush faces are kept once.

## 3. Classification with the fewest tests

Lévy needs the fewest tests among the mesh papers: one radial sort per polyline of intersection edges and one ray per connected component. Cherchi et al. use one ray per patch and shot about 80,000 rays for 3,800 booleans, about 21 each. EMBER carries a reference point with a known winding vector and traces short segments from it.

For a B-rep:

1. A face of A whose box misses the box of B has wB = 0.
2. Each crossing event already fixes the labels on both sides of its edge.
3. Radial order is needed only at edges of K with four or more fragments. For a transversal arc the sign of one triple product decides it for the whole arc.
4. Spread the labels with the offset union-find.
5. A component of K with no known label gets one point test. Aim a segment at a point that is already labelled, not at infinity.

Keep winding numbers for a second opinion. [Spainhour and Weiss](https://arxiv.org/abs/2504.11435) evaluate the generalized winding number of trimmed NURBS without needing a watertight model. They report averages of 0.33 to 21 ms per query on shapes with 2 to 228 patches, and up to 94 ms for the hardest class of query. A [May 2026 follow-up](https://arxiv.org/abs/2605.19200) adds a hierarchy that makes the cost sublinear. That suits an audit of a few points, not primary classification.

## 4. A posteriori proof

### The volume identity is weak

Let A split into outside and inside fragments, and B likewise. Then the union takes A_out + B_out and the intersection takes A_in + B_in. The sum contains every fragment once, whatever the labels say. So does vol(A−B) = vol(A) − vol(A∩B). In 1,000 trials with random fragment fluxes and random labels, the largest residual was 1.8e-15. The identity tests splitting and integration only.

Useful integral checks are these:

- The integral of the normal over the output boundary is zero, within the error bound. This finds gaps between curves and topology and nothing else, because it is zero for every closed body, right or wrong.
- 0 ≤ vol(A∩B) ≤ min(vol A, vol B), for each output shell as well as the total.
- Random points p, kept away from the boundary, satisfy w(C,p) = g(w(A,p),w(B,p)). The winding code must share nothing with the boolean. Of the tests here, only this one reliably finds a wrong shell label.

### The certificate

Store these with the result, so that a small separate checker can verify them:

1. Combinatorial: each half-edge is matched, loops are closed, labels are consistent, and all labels are 0 or 1.
2. Roots: for each carrier curve/surface pair, a list of parameter intervals. Each interval has a uniqueness proof (interval Newton) or an exclusion proof (value bounded away from zero).
3. Loops: for each patch pair without a branch, disjoint hulls or disjoint normal cones. A closed loop requires a pair of points with parallel normals ([MIT hyperbook](https://web.mit.edu/hyperbook/Patrikalakis-Maekawa-Cho/node109.html)).
4. Embedding: every tube/tube and tube/sphere overlap contracts to a shared vertex or edge, as Jackson requires. Sakkalis et al. prove the matching statement for interval solids: if the boxes cover the boundary, each box and each nonempty box overlap cuts the surface in one disc that separates the box into two balls, then the thickened solid is homeomorphic to the original.
5. Labels: one certified point test for each component of K.

This list does not prove that the output is the boolean of two solids near the inputs. That needs one movement of the inputs that explains all decisions at once, and such a movement need not exist. [Note 09](09-theory-tolerances.md) states what is likely to be true instead, for inputs whose features keep a gap, and marks it as not proved. [Note 08](08-theory-solids.md) has four conditions that prove a weaker and still useful thing, that the output is the boundary of a solid. Tangency at a spline point stays outside it, and must be merged under a local tolerance or refused.

## 5. Performance reported in the papers

| System | Result | Hardware |
|---|---|---|
| EMBER | 1.2 M input triangles in 34 ms (QuickCSG 1,010 ms, Mesh Arrangements 141 s); 20,000 faces in 1.6 ms on average; 20 cubes with shared top and bottom planes in 5.9 ms | i9-9900K, 8 cores |
| Cherchi et al. | 200,000 triangles interactively; 3,814 booleans in 4.5 min against 28.3 min for libigl | M1 Pro for the interactive part; 12-core i9 for the batch |
| [Guo and Fu 2024](https://mangoleaves.github.io/files/2024-mesh-arrangements/MeshArrangements.pdf) | Mean 0.04 s per Thingi10K model; about 15 times faster than Cherchi et al. 2020 (arrangement only) | i5-13400F |
| ESOLID | Box minus box 0.39 s; twisted box minus cylinder 22 s; two cylinders overlapping by 1e-45 needed 96 bits and 386 s | 300 MHz R12000 |
| [Berberich and Kerber](https://www.geometrie.tugraz.at/kerber/kerber_papers/bk-eaotadc-authprep.pdf) | Exact arrangement of 10 quadrics on a cyclide in about 1.6 s | 1 GHz machine |
| Hybrid B-rep 2025 | 17 times faster than OCCT, 2.3 times faster than Rhino and ACIS, per the slides | not in the slides |

ESOLID took 4.5 to 6.4 times as long as its inexact counterpart on the four parts with times for both. The inexact one failed on the others. ESOLID itself fails on some degeneracies, so exact numbers do not remove the need for coincidence handling.

The most useful numbers are in [Liang et al. 2025](https://www.jcad.cn/en/article/doi/10.3724/SP.J.1089.2024-00367), measured on an i7-10700K:

| Test (ship models) | Parasolid | ACIS | Theirs | OCCT |
|---|---|---|---|---|
| Assembly of 68 parts, 1,115 NURBS surfaces | 6.1 s | 21.8 s | 23.7 s | 597.8 s |
| 454 unions | 535 ms | 1,341 ms | 3,357 ms | 144,051 ms |
| 50 unions | 18.8 ms | 333 ms | 514 ms | 1,952 ms |
| One boolean, 4,347 edges and 2,098 faces | 0.072 ms | 13.3 ms | 172 ms | 1,408 ms |

The OCCT entries were matched to rows by position, because the extracted table is offset.

Parasolid took 0.4 to 1.2 ms per union in the middle rows. The last row is 34 ns per face, so Parasolid cannot have done real work on every face. We infer an early rejection or a persistent hierarchy. The paper does not explain it.

Newer work is thin. The [hybrid paper](https://yangjieyin.github.io/homepage/SIG2025/SIG25_slides.pdf) maps the B-rep to an error-bounded mesh, finds candidate intersections conservatively, refines them with Newton steps and runs a mesh boolean. Its slides list several small loops in one triangle and common intersections of several surfaces as limits. The same group's [2023 surface intersection](https://yangjieyin.github.io/homepage/ACMTOG2023/SIGA23-slides.pdf) gets the topology right through resultants and names speed as its limit. [Hass et al. 2007](https://www.math.ucdavis.edu/~hass/Research/Papers/GeomDesign/Consistency.pdf) prove correct topology for parametric pairs, given a reliable root solver. The prototype [robust-brep-booleans](https://github.com/HiroSakuraba/robust-brep-booleans) returns a verified result or a typed refusal on top of OCCT, and defers curved coincidence. We found no 2026 method that guarantees topology for general trimmed NURBS booleans.

## 6. A small cut on a large body

Let n be the faces of A, k the faces whose boxes meet the tool, and m the output fragments. The target is O(k log n + m). It can be lost in these ways:

- **Copying the body.** Use persistent arrays that copy only changed chunks.
- **Rebuilding the search tree.** Keep the box tree with the body. Refit only the paths above changed faces.
- **Labelling all faces.** Do not visit them. A face outside the tool's box is outside the tool, and the operation decides what this means. For an intersection, start from the tool and visit only faces of A in its box.
- **Checking whether the body fell apart.** Connectivity is global, so this is the hard one. First test whether the kept fragments around the cut are still joined through changed faces, which is usual for a hole or pocket. Otherwise run one search from each piece in turn and stop when all but one are exhausted, or when they meet. A split then costs about as much as the smaller piece. If the pieces are joined far away, the search can still reach O(n).
- **Validating or integrating everything.** Check only changed faces and their edges. Update volume and moments by subtracting old fragments and adding new ones.

## What Heartwood should take from this

### Recommendations

1. Build the merged complex K with (μA, μB) per fragment and select with c(F). Do not write a table of "on, same" and "on, opposite" cases.
2. Name an edge/face event by its carriers. The edge is S1∩S2 and the face lies on S3, so the key is the sorted triple plus a root number along the curve. The point is then found once, although three carrier curves pass through it.
3. Do not adopt a 26-bit integer grid. Over 1 m it has steps of about 15 nm, coarser than Jackson's 5 nm. Treat the stored f64 plane coefficients as exact, and evaluate the 3×3 and 4×4 determinant signs with a filter and exact expansions as fallback.
4. Make the carrier curve the owner of branches. Compute its topology once per leader pair and region, including closed components and singular nodes, and cut it with sorted events.
5. Separate decisions from positions. A decision is `Certain(sign)`, `Identity` or `Undecided`. Only the first two may reach topology code.
6. Use star clusters with leaders and cannot-link pairs.
7. Resolve `Undecided` in a fixed ladder: f64 intervals, double-double, 256-bit, merge under a local tolerance, refuse. Each merge reduces the number of classes, so the ladder ends. Cap the tolerance (for example at a tenth of the smallest adjacent edge) and refuse beyond it.
8. Certify root counts for each curve/surface pair. No law can see a paired miss.
9. Classify a second vertex for each shell and handle, so that L1 has something to compare.
10. When a law fails, refine only the entities it names.
11. Run the independent winding audit on every fuzz case.
12. Benchmark many small unions on a growing body, and one cut on a body of 2,000 faces. Track time against k, not n.

### The algorithm

```text
boolean(A, B, g) -> Result<(Body, Certificate), Refusal>

1  Broad phase
   pairs = boxtree(A) x boxtree(B), boxes grown by tolerances
   if no pairs: label shells by one point test each, go to 9

2  Carriers
   for each candidate face pair: map surfaces to leaders over the shared box
   result per pair: SAME | DISJOINT | TRANSVERSAL | TOUCH | CLOSE

3  Nodes, lowest dimension first, each stored under a carrier-set key
   V/V   same carrier set, or spheres overlap -> one node class
   V/E   vertex on carrier curve, inside the interval -> node on the edge
   V/F   vertex on leader and inside the trim -> node on the face
   E/E   needed only when both edges lie in one leader: 2D intersection
   E/F   certified roots of curve on leader; sign from tangent . normal
         root inside f' by its 2D trim, reusing V/F and E/E nodes on the trim
   skip E/F when the edge already lies in the leader of f'

4  Carrier curves, for each pair TRANSVERSAL, TOUCH or CLOSE
   closed form for plane, cylinder, cone, sphere and torus pairs where known
   otherwise subdivide until each patch pair is excluded, loop-free or isolated
   insert singular points and one point per closed loop as nodes

5  Arcs
   sort all nodes on the carrier curve
   arcs(f,f') = intervals(curve in f) ∩ intervals(curve in f')
   a component without nodes: one point-in-face test in f and one in f'

6  Laws
   check L1*, L1'*, L2* and L2; on failure refine the named entities
   and repeat from the lowest changed step, using the ladder

7  Split faces
   per leader: planar overlay of old edges, arcs and coincident boundaries
   trace regions by angular order at nodes; nest loops
   emit fragments with (μA, μB); merge equal fragments of A and B

8  Labels
   radial order at each edge of K with four or more fragments
   offset union-find: across a fragment add (μA, μB), across a wedge add 0
   contradiction -> refusal or refinement at that edge
   seed each component: box rule, else one certified point test
   check that all labels are 0 or 1

9  Select and sew
   keep F with c(F) != 0, reverse it when c(F) = -1
   at edges with more than two kept fragments pair them by radial order,
   so that each pair bounds one wedge of material (note 08); pair them again
   when a body is turned inside out;
   or refuse if the caller wants manifold output
   untouched faces of A are kept or dropped without a visit, by the box rule

10 Clean
   join fragments with the same carrier and source across a removed edge
   drop nodes with two edges on one carrier curve

11 Certify
   local half-edge check, tube conditions, integral of normals,
   root and loop records; otherwise refuse and return A and B unchanged

12 Commit
   path-copy changed chunks, refit box tree, update mass properties
```

Build it in stages: planes only; then plane and cylinder with shared cylinders; then the other quadrics and tori; then splines, where step 4 may refuse. Steps 5 to 12 do not change between stages.

### Ideas beyond the literature worth trying

- **Cohomology as an error locator.** Treat the failed law sums as a residual r on K. Solve for the smallest set of events whose change makes r zero, weighted by each event's distance from its decision boundary. A single missed root should point to one edge and one face.
- **Two tables at once.** Compute crossings from Smith's shadow table, which always closes, and from the root finder, which is accurate. Refine where they disagree.
- **Coincidence from design intent.** When a feature is built on a face, give it that face's carrier id. The boolean then reads flush contact as identity, with no numeric test.
- **Undo-aware booleans.** Store the certificate, node table and arcs with the feature. When a parameter changes, recheck the stored root intervals first. If they still hold, only positions change.
- **Metamorphic fuzzing.** Compare (A−B)∪(A∩B) with A, A∪B with B∪A, and a rigid motion of the inputs with a motion of the output. [Note 08](08-theory-solids.md) has a table of 23 laws for this. Compare random points as well as volumes, because no identity between volumes finds a wrong label. Compare Euler numbers only after both sides are in one coarsest form. Generate cases with contacts at 0, 0.5, 1 and 2 times the tolerance.
- **A checker proved separately.** The certificate checker needs only integer sums and interval evaluations. Keep it small, share no code with the kernel, and consider proving it formally.

### Open questions

- The closure theorem covers transversal and identical contacts. A proof for tangent nodes merged under a tolerance needs a statement about where a merged sphere may sit, and we do not have one.
- Star clusters depend on the sort order. Regeneration needs a stable key to give the same faces each time.
