# What the open source kernels do

This note describes how the open source solid modelling kernels work, where they are slow and where they give wrong answers. It comes from reading their source code and issue trackers on 24 December 2026. We built and ran nothing. Failure reports and timings are the reporters' own. Expected volumes come from the issue or from a closed formula that we recomputed. "Our reading" marks an inference.

The theory behind the failures described here is in [note 08](08-theory-solids.md) (what a boolean has to decide), [note 09](09-theory-tolerances.md) (tolerances) and [note 13](13-theory-measures.md) (tests for inside and audits).

## What was read

| Kernel, pinned to the commit read | Short path used below | Licence |
|---|---|---|
| [Open CASCADE (OCCT)](https://github.com/Open-Cascade-SAS/OCCT/tree/bac8398) 8.1.0 dev | `BOPAlgo/`, `BOPDS/`, `BOPTools/` and `IntTools/` in `src/ModelingAlgorithms/TKBO/` | LGPL-2.1 with exception |
| [SMLib, in usd-brep](https://github.com/NVIDIA-Omniverse/usd-brep/tree/f5aa90d) | `Sm*` in `source/SMLib/` | Apache-2.0 |
| [SolidCore](https://github.com/tangency-labs/solidcore/tree/4b2a82a), a Rust descendant of SMLib | `sc/` = `crates/solidcore-kernel/src/` | Apache-2.0 |
| [springrep](https://github.com/springcraft-ai/springrep/tree/ec9524d), Rust | `springrep/` | MIT OR Apache-2.0 |
| [Manifold](https://github.com/elalish/manifold/tree/48cd525), triangle meshes | `manifold/src/` | Apache-2.0 |
| [truck](https://github.com/ricosjp/truck/tree/bb625a7), Rust | `truck-*` | Apache-2.0 |
| [Fornjot](https://github.com/hannobraun/fornjot/tree/7e85668), Rust | none | 0BSD |

Fornjot has shut down. We also looked briefly at brepkit (AGPL-3.0), next.BREP (its own Autodrop3d licence), monstertruck, vcad and Gensolid (Apache-2.0), and cadrum (MIT, wraps OCCT).

## 1. Data structures and memory

**OCCT** stores a shape as a shared handle plus a location and an orientation (`TopoDS_Shape.hxx:321`). Children sit in a linked list (`TopoDS_TShape.hxx:185`). There are no parent pointers, so finding an edge's faces means walking the body. An edge holds a linked list of curve representations, each a separate heap object (`BRep_TEdge.hxx:79`). The boolean copies all of this into an indexed table, `BOPDS_DS`, and allocates each edge fragment ("pave block") separately (`BOPDS_DS.cxx:446-510`).

**SMLib** is a radial-edge graph. Every use of an edge by a face is an object with pointers to its neighbours around the edge (`SmEdgeuse.h:91-98`), in doubly linked lists. A block allocator hands out 25 elements at a time (`SmMemBlockMgr.h:57`).

**SolidCore** keeps that model in typed arenas with `u32` ids (`sc/topology.rs:149`). Removed slots stay empty for good. Each vertex and edge owns its own `Vec` of uses (`:323`, `:350`), so a body still makes several heap allocations per entity. Geometry is shared and copied on write.

**springrep** also uses arenas and typed ids. It never edits a solid: each operation builds a new arena (`springrep/doc/design.md`, "Representation").

**truck** puts every point, curve and surface behind its own `Arc<Mutex<..>>` (`truck-topology/src/lib.rs:109-176`). It merges points by hashing them to a grid cell of 2e-6 (`truck-shapeops/src/transversal/polyline_construction/mod.rs:32`). Two points a nanometre apart can fall in different cells (our reading).

**Manifold** stores one array per field: half-edge starts, pairs and vertex positions (`shared.h:282`, `impl.h:64`).

## 2. Boolean pipelines

### SMLib and SolidCore

The drivers are `SmMerge::ManifoldBoolean` (`SmMerge.cpp:2914`) and `manifold_boolean_translated` (`sc/boolean/merge/p4.rs:4776`).

1. If the bodies are centred more than 1000 mm from the origin, move both nearer to it (`sc/boolean/merge/p1.rs:2026`).
2. For each face pair whose boxes meet, test for coincidence, then intersect the surfaces (`SmTopologyIntersector.cpp:1585`).
3. Turn the curves into trial edges and vertices, close gaps, and imprint them on both bodies as matched edges (`:1112`, `:2256`, `:2307`). Loop repair retries up to 10 times (`:6113`).
4. At each matched edge, sort the four faces by angle to label them inside, outside or coincident (`p4.rs:1640`).
5. Flood the labels across faces without crossing matched edges. Test each untouched component with one ray (`p4.rs:2841`).
6. Keep faces by a table for the operation, join them and remove redundant edges.

SolidCore's documentation says the angle sort and the ray are decided by thresholds of 10° and 0.5°, and "neither is a certificate" (`solidcore/docs/booleans.md`).

### OCCT General Fuse

`BOPAlgo_PaveFiller::PerformInternal` (`BOPAlgo_PaveFiller.cxx:243-364`) computes contacts by rising dimension: vertex/vertex, vertex/edge, edge/edge, vertex/face, edge/face, face/face. A "pave" is a vertex at a parameter on an edge. Paves cut edges into pave blocks, and coincident blocks form a "common block". The filler then splits edges and builds parameter-space curves.

`BOPAlgo_Builder` rebuilds from the bottom: split edges, wires, split faces, merged coincident ("same domain") faces, shells, solids. The requested operation selects from these pieces (`BOPAlgo_BOP.cxx:592`, `:880`).

The weakness is the order. Face/face intersection finds the true section curves last, after the vertices they should end on were fixed. A tolerance may grow during the run, but contacts are recomputed only once, and only for vertices that grew (`BOPAlgo_PaveFiller.cxx:300`, `:368-433`).

### springrep

It uses the same rising order, taken from [Jackson 1995](https://ftp1.cs.wisc.edu/pub/users/prem/jackson-SM-95.pdf), with two changes. Edge/face hits are placed after all face/face curves are known, steepest crossing first, so input order does not matter. Faces within 1e-6 mm of each other are first snapped together (`springrep/src/boolean/snap.rs`). An operation that cannot meet its tolerance returns an error.

## 3. Where a bare epsilon decides

OCCT's boolean toolkit has 303 lines that use a literal or `Precision::` tolerance. The fillet package `ChFi3d` has 142 lines with literal exponents. The dangerous sites are pairs that answer the same question differently:

| Question | First rule | Second rule | Result |
|---|---|---|---|
| OCCT: does this curve end at this vertex? | Sum of tolerances, about 2e-7 (`BOPAlgo_PaveFiller_6.cxx:2985`) | Squared gap 2e-7, so 4.5e-4 (`:2819`) | The second rule never sees some vertices. A curve end 1.1e-6 away gets a second vertex, the loop stays open, and the cut does nothing ([#1852](https://github.com/Open-Cascade-SAS/OCCT/issues/1852)). |
| OCCT: are these faces the same? | One interior point projected on the other face, 1e-7 plus tolerances (`BOPTools_AlgoTools.cxx:1185-1251`) | Tangency test during face/face (`IntTools_FaceFace.cxx:719`) | Spheres 1e-3 apart count as one ([#1766](https://github.com/Open-Cascade-SAS/OCCT/issues/1766), our reading). |
| SolidCore: do these touch? | Contact at 1e-5 (`sc/geom/tol.rs:518`) | Coincidence at the sum of two zones, 2e-5 | A groove 1e-5 to 2e-5 deep vanished. The fix in progress is one shared rule (`tol.rs:594`). |
| SMLib: which side is this face on? | Face angles over 10° decide at the edge (`SmEdge.cpp:1551`) | Below 10°, step away and test again | Near tangency, the answer depends on the step length. |

Other bare values that decide topology in OCCT:

- Solid state from one point at 1e-11 (`BOPAlgo_Builder_3.cxx:846`).
- Edge/face contact at 8e-5 and 9e-5 (`IntTools_EdgeFace.cxx:709`).
- Edge/edge angle 5e-3 (`IntTools_EdgeEdge.cxx:1142`).
- A step into the face of 5e-6, or 5e-4 on spheres and splines (`BOPTools_AlgoTools.cxx:2308-2348`).
- Face/face tolerance raised to 5e-6 if either face is not analytic (`BOPAlgo_PaveFiller_6.cxx:3965`).

SolidCore has its own set: a 10° sector angle in two files (`sc/query/edge.rs:97`, `sc/query/face/p3.rs:4621`), a tangent sine of 0.017 (`sc/surface/surface/p6.rs:139`) and a 2° crossing angle (`sc/topology/brep/validation/crossing.rs:54`).

springrep has three named constants in one file: linear 1e-7, tangent 1e-6 and angular 1e-10 (`springrep/src/tol.rs:5-20`).

## 4. Performance

**A small cut on a large body costs O(body) in OCCT, SMLib and SolidCore.** OCCT indexes every subshape of every argument (`BOPDS_DS.cxx:294`). It builds one box tree over all of them and queries that tree against itself, so it also lists neighbours inside the same body and then discards them (`BOPDS_Iterator.cxx:279-335`). SolidCore refreshes cached topology for the whole body on entry and exit (`sc/topology.rs:2620`). Manifold queries every half-edge and re-sorts the whole output (`boolean_result.cpp:940`), so it is O(n log n) unless the bounding boxes miss.

**Some costs are worse than linear.**

- For every face pair, OCCT's `GetStickVertices` scans all earlier contacts (`BOPAlgo_PaveFiller_6.cxx:2873`).
- OCCT's fillet rebuilds data for every edge of both faces at each tangency check. On a plate with n×n pockets, 148 edges took 0.39 s and 788 took 26.1 s ([#1746](https://github.com/Open-Cascade-SAS/OCCT/issues/1746)).
- SolidCore splits a face one edge at a time and rescans the face each time. A wavy pocket with 1000 sides took 0.74 s, and one with 4000 took 12.7 s ([#38292](https://github.com/tangency-labs/solidcraft/issues/38292)).
- Two simple faces took OCCT 12 minutes ([#1676](https://github.com/Open-Cascade-SAS/OCCT/issues/1676)).

**Skipping untouched faces pays.** springrep reports that a 25,676-face assembly cut by a dowel fell from 0.9 s to 0.02 s, and by a plate from 368 s to 3.7 s. It uses a hierarchy of hull boxes, one ray per untouched group, and a mesh separation filter only above 256 face pairs, because below that the filter cost 40% more.

**Published comparison.** The [brep-conformance](https://springcraft-ai.github.io/brep-conformance/) run of 23 December 2026 has 5,217 cases. A case passes at 1e-7 mm. Time is a geometric mean over the cases that kernel passes.

| Kernel | Passed | Time |
|---|---|---|
| springrep | 100% | 11.0 ms |
| next.BREP 0.40.0 | 99.6% | 45.8 ms |
| SolidCraft 0.69.1 | 72.7% | 532 ms |
| OCCT 8.0.2 | 71.4% | 67.5 ms, 8 crashes, 18 timeouts |

The owner of springrep also owns the suite, so its 100% is weak evidence. Parasolid is not in it.

## 5. Known failure classes

We read issues for OCCT, SMLib, SolidCraft (which holds SolidCore's issues), FreeCAD, CadQuery and build123d. Most reports fall into five classes:

1. Curved faces that nearly coincide or nearly touch.
2. Seams: an identical shape with its parameter origin turned gives another answer.
3. Order: swapping operands, faces or edges changes the result.
4. Clean-up after a correct boolean. OCCT's `UnifySameDomain` breaks valid results where a sphere's seam crosses a cap ([build123d #1428](https://github.com/build123d/build123d/issues/1428), [#1512](https://github.com/build123d/build123d/issues/1512)).
5. Fillets that meet a corner, a seam, another fillet or a tangent face ([FreeCAD #5799](https://github.com/FreeCAD/FreeCAD/issues/5799), [CadQuery #1399](https://github.com/CadQuery/cadquery/issues/1399)).

Most of these are silent. OCCT reports success, and its checker often accepts the result.

**Volume identities do not catch the worst ones.** We tested the reported wrong values against vol(A−B) + vol(A∩B) = vol(A) and vol(A∪B) + vol(A∩B) = vol(A) + vol(B). The wrong answers in OCCT #1766, #1925 and #1852 and in [SolidCraft #37600](https://github.com/tangency-labs/solidcraft/issues/37600) satisfy every identity we had numbers for, because the kernel mislabelled a whole face the same way in each operation. [Note 04](04-robust-booleans.md) explains why this must happen.

## 6. Manifold and Smith's method

Manifold implements [Julian Smith's thesis](https://www.cl.cam.ac.uk/techreports/UCAM-CL-TR-766.html). Smith calls a boolean "topologically robust" if valid input topology always gives valid output topology, whatever the rounding errors.

### Shadows and winding numbers

Give each entity a dimension: vertex 0, edge 1, facet 2, solid 3. For an entity a of A and b of B with dimensions adding to k, the integer X(a,b) says whether they cross when only the first k coordinates are considered. The shadow S(a,b) equals X(a,b) if b lies above a in coordinate k+1, and 0 otherwise. Two vertices always have X = 1.

Each X is a signed sum of shadows one level down, over the boundary of a and the boundary of b (thesis, table 4.1):

- Vertex and edge: compare x with both ends.
- Vertex and facet: sum the shadows of the facet's edges. This is the winding number in the plane.
- Edge and edge: sum four vertex/edge shadows.
- Edge and facet: sum the edge's two end shadows and its shadows against the facet's edges. Nonzero means they cross in space.
- Vertex and solid: sum the shadows of the facets above the vertex. This is the winding number in space.

Manifold's names are `Shadow01`, `Kernel11`, `Kernel02`, `Kernel12` and `Winding03_` (`boolean3.cpp:180`, `:212`, `:307`, `:387`, `:602`). A crossing point is interpolated between one lower-level pair where b shadows a and one where it does not. Smith proves that such a pair always exists.

The guarantee comes from reuse. Every decision is a sum over the same table of comparisons, so a wrong comparison appears twice with opposite signs and cancels. Even random coordinates would give a valid, though meaningless, topology (section 4.9).

### Perturbation and epsilon-valid

Smith treats a tie as if B had moved an infinitely small distance along the axis. Manifold chooses the direction by operation: a union expands both solids, while a difference or intersection shrinks the first and expands the second (`boolean3.cpp:692-700`). Touching cubes therefore join.

The current commit goes further than exact ties, which corrects note 04. Values closer than the smaller mesh's epsilon count as ties (`:35`). They are decided by comparing copies whose vertices moved about a quarter of that distance, so that each adjacent plane stays parallel to itself (`:52`, `:99-114`). Closure survives, because it does not depend on how a comparison is answered (our reading).

A mesh is [epsilon-valid](https://github.com/elalish/manifold/wiki/Manifold-Library) if moving each vertex by less than epsilon can remove all overlap. Manifold guarantees closed output. It aims for epsilon-valid output, but says this cannot be proven.

### What curved faces need

Smith thought a curved version unlikely (section 9.2.4), because stored curves and vertices drift away from their surfaces. A triangle also has properties that a curved face lacks:

1. **Single-valued pieces.** "Above" must have one answer. Edges must be split where they turn back in x or y, and faces along their silhouettes.
2. **Several crossings.** An edge can meet a face many times. A sum of signs hides a missed pair, so the kernel needs an ordered, certified root list.
3. **Closed loops.** Two faces can meet in a loop that touches no edge. The shadow table cannot see it, so a separate loop test is needed.
4. **Shared points.** Each crossing must be computed once and referred to by id.
5. **Coincidence.** Perturbing two equal cylinders creates slivers. Merge equal surfaces first.

Note 04 gives closure laws for curved cells that avoid the projection, so items 1 and 4 become simpler there.

## 7. Licences

This is our reading and not legal advice.

- Ideas, algorithms and published mathematics may be reimplemented under any licence.
- Heartwood offers a choice of MIT or Apache-2.0. Code from an Apache-only project cannot be offered under MIT, so porting from SMLib, SolidCore, Manifold or truck would break that choice.
- springrep and brep-conformance use Heartwood's own licence pair, so reuse with notices is possible. Our rule is still to copy no code.
- OCCT (LGPL), brepkit (AGPL) and next.BREP (which requires changes to be assigned to its company) carry the most risk. Whoever writes a part of Heartwood should not have that part of their source open.
- Apache-2.0's patent grant may not cover an independent reimplementation.
- Rebuild the shapes from issues in our own code. Do not copy scripts or attached models.

## What Heartwood should take from this

1. **Store each contact decision once.** Keep a table keyed by entity pair (apart, crossing, tangent, equal). Every later step reads it, and no later step measures distance again. Two rules can then no longer disagree, as they do in section 3.
2. **Decide surface pairs before face pairs.** Classify two analytic surfaces from their parameters. Two spheres 1e-3 apart are different surfaces, whatever one sample point says.
3. **Put all tolerances in one file.** Add a check that fails the build on a literal below 1e-3 in the topology code.
4. **Find section curves before placing vertices on them.** Then place edge/face hits by crossing angle, steepest first, with ties broken by position.
5. **Never widen a tolerance silently.** Return a named error that carries the two entities and the measured gap.
6. **Make cost follow the cut.** Keep the box tree on the body between operations and query it with the tool. Share untouched faces by reference, and classify each untouched group once. Test that a hole in a 100,000-face plate touches fewer than 100 faces.
7. **Split a face once.** Collect all its new edges, then build the loops in one pass. Test that time per edge stays flat from 500 to 4000 sides.
8. **Use flat arenas.** Use `u32` ids, one array per field, and ranges into a shared array where SolidCore has a `Vec` per entity. Store edge-to-face links, which OCCT lacks.
9. **Give every solver a work limit** and a cancel signal. Reaching the limit is an error, never a guess.
10. **Treat seams as bookkeeping.** No seam may create a vertex that changes a result. Run each test with the seam turned to 0°, 45°, 90° and a random angle.
11. **Make clean-up a separate, checked step.** Compare volume, area and closure before and after, and keep the original if they differ.
12. **Check results with an independent winding test.** Sample points just off each input face, on both sides, at a distance below the smallest feature. Random points would miss the 1e-3 crescent in case 1. Keep the volume identities as a cheap extra.
13. **Write a brep-conformance adapter early.** The suite calls kernels as external processes, so it adds no dependency. Report OCCT's score from the same machine beside ours.

## Failure cases to turn into tests

Lengths are in mm. Run each case with operands swapped, seams turned and the whole model moved by (5000, 5000, 5000). Face counts are ours and assume that faces on the same surface are merged.

| # | Shapes | Expected | Wrong result reported |
|---|---|---|---|
| 1 | Two spheres r=100, offset 0.001 along x | Common 4188758.7889, cut 31.4159, fuse 4188821.6207 | Cut 0 ([OCCT #1766](https://github.com/Open-Cascade-SAS/OCCT/issues/1766)) |
| 2 | Torus R=80 r=20 and a copy moved by (1,0,0) | Cut about 12800 (8rR·offset) | Cut 0 ([#1921](https://github.com/Open-Cascade-SAS/OCCT/issues/1921)) |
| 3 | Same torus, copy moved by (0,0,1) | Cut 20104.0984 | None. This is the control |
| 4 | Two identical cylinders r=13 h=10, both with their seam at 0.25 rad | Common 5309.2916, cut empty | Common 0 ([#1925](https://github.com/Open-Cascade-SAS/OCCT/issues/1925)) |
| 5 | Cylinders h=2, r=1 and r=1.00001, axes crossing at right angles at mid-height | Common 5.33341, fuse 7.23308 | Fuse invalid ([#1767](https://github.com/Open-Cascade-SAS/OCCT/issues/1767)) |
| 6 | Cylinder r=3 length 75.9013 ending on the axis of a second r=3 length 42, placed as in the issue | Cut 2071.1958, common 74.8615, fuse 3258.7178 | Cut unchanged ([#1852](https://github.com/Open-Cascade-SAS/OCCT/issues/1852)) |
| 7 | Any solid with 7 flat faces and 1 cylindrical face, fused with its copy | Its own volume, 8 faces | Empty ([#1687](https://github.com/Open-Cascade-SAS/OCCT/issues/1687)) |
| 8 | Cutter of volume 50.26548 in a solid of 9424.77796, cutter faces in every order | 9374.51248 each time | Depends on order ([#1725](https://github.com/Open-Cascade-SAS/OCCT/issues/1725)) |
| 9 | Three cylinders d=4 h=20, axes 0.5° apart, placed as in the issue | Fuse 268.2632, one solid | 511.1118, two solids ([#1935](https://github.com/Open-Cascade-SAS/OCCT/issues/1935)) |
| 10 | Threaded hole in a block, depths 11.488 and 11.489 | About 7666.516 at both | 7735.4508 at 11.489 ([#1629](https://github.com/Open-Cascade-SAS/OCCT/issues/1629)) |
| 11 | Box 8×8×8 and sphere r=5, same centre | Fuse 599.9646 with 12 faces, sphere minus box 87.9646 in 6 pieces | A cap lost in clean-up ([build123d #1428](https://github.com/build123d/build123d/issues/1428)) |
| 12 | Box 60×40×10, plus a loft from 30×15 at z=−11 to 30×20 at z=1, flush at x=−30 | Fuse 29706.25, 10 faces | Invalid after clean-up ([build123d #1215](https://github.com/build123d/build123d/issues/1215)) |
| 13 | Cone r 12 to 5, h=6. Cylinders r=3 and r=2 stand on its face at mid-height, on the seam | Ring area 15.8627 | No cut ([build123d #1597](https://github.com/build123d/build123d/issues/1597)) |
| 14 | Torus R=10 r=2.5, cylinder r=4 h=11 based at (8.500001,0,−1) | Fuse 1679.4214, common 107.1994 | 552.9203 and 1233.7006 ([SolidCraft #37600](https://github.com/tangency-labs/solidcraft/issues/37600)) |
| 15 | Cylinder r=7.006 h=60 cut by one of r=7.00597 h=60 at 70°, axis 0.000033 off centre | 7300.389. One solid: a strip 0.000063 thick still joins the halves, though the issue expects two | Half the volume, 3650.234 ([#38848](https://github.com/tangency-labs/solidcraft/issues/38848)) |
| 16 | Two parallel cylinders r=450 h=1390, overlapping by 1e-6 | About 1768559584, or a named refusal | Half of it ([#37969](https://github.com/tangency-labs/solidcraft/issues/37969)) |
| 17 | 10-cube minus a centred 6-cube, then fused with the 6-cube | 1000, 6 faces | 0 in one operand order ([usd-brep #50](https://github.com/NVIDIA-Omniverse/usd-brep/issues/50)) |
| 18 | Box 30×20×10, fillet one vertical edge r=3, then the top arc r=1 | 5980.6858 after the first fillet, then valid | Second fillet fails ([usd-brep #29](https://github.com/NVIDIA-Omniverse/usd-brep/issues/29)) |
| 19 | Box 40×40×20, blind holes Ø20 at the centre and Ø6 at x=11, both 10 deep, then floor fillet r=0.2, 0.5 and 1 | 28651.1333 before the fillet, then valid | Invalid fillet ([OCCT #1923](https://github.com/Open-Cascade-SAS/OCCT/issues/1923)) |
| 20 | Hemisphere r=10 revolved about x, y and z, shelled inward by 1 with the flat face open (sizes are ours) | 567.5811, 3 faces, for all three axes | Fails about z only ([FreeCAD #19184](https://github.com/FreeCAD/FreeCAD/issues/19184)) |
