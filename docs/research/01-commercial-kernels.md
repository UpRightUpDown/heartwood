# What the commercial kernels do

Researched 24 December 2026 from public sources. Text marked **Inference** is our reading, not something a vendor has said.

The theory behind the subjects of this note is in [note 08](08-theory-solids.md) (solids and their boundaries), [note 09](09-theory-tolerances.md) (tolerances) and [note 12](12-theory-offsets.md) (blends, shells and offsets).

I did not use the copies of the Parasolid Functional Description and manuals on Scribd and q-solid.com, because their licence status is unclear. Siemens says it [published the XT specification](https://www.plm.automation.siemens.com/media/global/ja/parasolid_deliver_quality_components_in_the_drive_for_success_white_paper_tcm57-76028.pdf). The [2008 XT reference](https://ww3.cad.de/foren/ubb/uploads/schulze/XT_Format_April_2008_tcm73-62642.pdf) cited below as "XT" is a third-party mirror and still carries a Siemens copyright notice, so cite it and do not copy its text or structs.

## 1. Data model

XT describes this Parasolid topology:

- A body divides all of space into regions, each solid or void. One region is infinite and must be void.
- A shell is a connected part of a region's boundary, stored as (face, side) pairs plus wireframe edges, or one lone vertex. A face can appear twice in one shell, once per side.
- A loop is an ordered ring of fins, or one lone vertex. A fin is one use of an edge by a loop. An edge orders any number of fins by angle.
- Body types are solid, sheet, wire and general. The first three are restricted cases of the same structure. General allows mixed dimension and non-manifold.
- Attributes attach to most entities but not to fins. The attribute definition says what happens to the data when its owner changes.

Curves and surfaces that come from other geometry are stored as recipes:

| Object | Stored as |
|---|---|
| Intersection curve | Two surfaces, two end limits, and a chart of points with chordal and angular error. XT says this is enough to evaluate the curve precisely at any point |
| SP-curve | A 2D B-curve in one surface's parameter space |
| Rolling ball blend | Two supporting surfaces, a spine curve and two signed offsets |
| Blend boundary | A construction surface that points at the blend, so the trim curve is itself an intersection curve |
| Offset surface | Base surface and signed distance |

Singular points, where the surface normals are parallel or a surface degenerates, are called terminators. They are allowed only at the ends of an intersection curve. The chart stops just short of them.

George Allen of Siemens [confirms](https://ww3.cad.de/foren/ubb/uploads/Meinolf+Droste/allen.pdf) that offsets, rolling ball fillets and intersection curves are procedural and "not spline approximations".

ACIS appears to lean more on stored approximations (**Inference**). In the [SAT 7.0 format](https://paulbourke.net/dataformats/sat/index.html), a spline surface carries a B-spline and a fit tolerance.

## 2. Tolerances

The defaults in XT are a linear precision of 1.0e-8 and a size box of 1000. An edge or vertex with no stored tolerance is "accurate" and is treated as having half the linear precision. I found no public source for the angular precision.

In metres that is 10 nanometres inside a 1 km cube. Bentley's help says a [1 km working area gives 1e-8](https://docs.bentley.com/LiveContent/web/MicroStation%20Help-v25/en/AdvancedUnitSettings.html), and that a larger area makes solids less accurate. **Inference**: at 500 m a double has a spacing of about 6e-14, so 1e-8 leaves roughly five decimal digits for rounding error.

A tolerant edge drops its 3D curve. Each fin gets its own SP-curve, and the SP-curves must stay within the edge tolerance of each other (XT). There is then no master curve, only a tube.

[Jackson's 1995 paper](https://ftp1.cs.wisc.edu/pub/users/prem/jackson-SM-95.pdf) describes how Parasolid decides coincidence:

- Tolerances belong to topology. Points, curves and surfaces count as exact.
- Two entities are tested against the sum of their tolerances.
- When entities match, the result takes the larger tolerance.
- If an operation cannot be done consistently, the kernel enlarges local tolerances and removes redundant topology until it can.

The paper admits three gaps: face tolerances always took the default, general compression of topology was not finished, and tolerance growth was not solved. I found no public statement that these were closed.

Creo 7 moved its templates to [absolute accuracy of 0.01 mm](https://support.ptc.com/help/creo/creo_pma/r7.0/usascii/whats_new_pma/part-absolute_accuracy_default.html). ACIS files record a resolution of about 1e-6 (SAT 7.0). C3D was still [adding local tolerances](https://c3dlabs.com/blog/products/c3d-modeler-where-is-it-going-to/) in 2024.

## 3. Booleans

Jackson gives the algorithm:

1. **Imprint**, from low dimension to high: vertex-vertex, vertex-edge, edge-edge, vertex-face, edge-face, face-face. The output is a list of matched topology on the two bodies.
2. **Join** the bodies into one non-manifold model.
3. **Select** regions by inside or outside. Imprinting has already made that unambiguous.

Low dimension comes first so that face-face intersection can skip curves already known from edges. Jackson says this matters because near-tangent intersection curves are "very unstable" to compute. Sewing is the same code without the edge-face and face-face steps.

ACIS runs the ordinary boolean first. If it fails, a [prepare step](https://blog.spatial.com/what-to-do-when-your-3d-modeling-boolean-operations-fail) looks for reported problems such as near-coincident faces, repairs them on both bodies and tries again. Of the failures this fixes, 70% need one pass.

### Why Parasolid is fast

A [2025 paper from Tsinghua and Nankai](https://www.jcad.cn/cn/article/pdf/preview/10.3724/SP.J.1089.2024-00367.pdf) timed four kernels on ship models with an i7-10700K:

| Test | Parasolid | ACIS | Theirs | Open CASCADE |
|---|---|---|---|---|
| Hull, 68 NURBS bodies | 6.1 s | 21.8 s | 23.7 s | 597.8 s |
| C2, 454 operations | 0.53 s | 1.34 s | 3.36 s | 144 s |
| M1, 57 operations | 1.10 s | 1.09 s | 1.95 s | 3.30 s |

That puts Parasolid at 98 times the speed of Open CASCADE on the hull, and at about 1.2 ms per operation on C2. ACIS ties or wins on several small cases. In the drilling tests, Parasolid and ACIS time barely grew with hole count, while Open CASCADE time grew steeply.

Ignore the paper's Table 5 as a target. It shows Parasolid at 0.02 to 0.15 ms on pairs with up to 4,300 edges, which may be early rejections or failed calls (**Inference**).

No vendor explains the speed. The likely causes, all **Inference**:

- Work follows the faces that interact, not the size of the body. The flat drilling curves fit a spatial index that rejects untouched faces early.
- Analytic pairs have closed forms, procedural curves avoid spline fitting, and imprinting in dimension order skips tangent cases.

A Siemens brochure lists a ["nondestructive section"](https://www.plm.automation.siemens.com/zh_cn/Images/3847_tcm78-7382.pdf) that computes section outlines without altering the model, so drawing views do not pay for a boolean. It also lists region matching for booleans, with no detail on either.

## 4. Blends, shells, offsets and tapers

**Rolling ball.** The spine is the intersection of the two support surfaces after each is offset by its radius. Cross sections are arcs around the spine (XT). A blend is therefore one more offset and intersection, and it reuses the same solver.

**Cliff edge.** When a face is too narrow, the ball rolls on the edge. XT stores this as a normal blend in which one support is a zero-radius blend around that edge. Overflow becomes a change of support, with no new surface type.

The expired [US5774359](https://patents.google.com/patent/US5774359A/en) covers the same construction: intersect the offset of one surface with a pipe around the other surface's boundary.

**Approximate blends.** Jackson describes variable-radius blends built to a supplied tolerance and sewn in along tolerant edges, which leaves the rest of the model exact.

**Range.** Parasolid lists rolling ball, variable radius, face-face, three-face, cliff-edge, curvature continuous, hold line, disc and conic blends, with automatic overflow and repair of self-intersections ([brochure](https://www.plm.automation.siemens.com/zh_cn/Images/3847_tcm78-7382.pdf)). Face-face blends need no shared edge, so they can cross gaps and swallow small features (**Inference**).

**Vertices.** Where blends meet, [setback vertex blends](https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/8004517) stop each of the n edge blends some distance short and fill the rest with a patch of up to 2n sides. I found no public account of how Parasolid builds its vertex or y-shaped blends.

**Shelling, offset and taper.** The same brochure says hollowing and offsetting remove self-intersections automatically, and that direct edits such as offset and taper regenerate the surrounding faces in a single step. It does not say how.

Allen is candid about the limits. Filleting can take up to 40% of modelling time on castings and stampings. The functions are "often unpredictable, counter-intuitive, and prone to failure". Results depend on edge order, and the rolling ball surface itself often self-intersects.

## 5. Rollback, tracking and threads

XT shows that partitions, parts and deltas can each be saved. A partition file holds the current pmark and the highest pmark id. Attribute definitions hang off the partition because deleted entities "may reappear on rollback". **Inference**: a delta is a reversible change log between pmarks, and entity identity survives undo.

The brochure adds that entity tracking is built in and that callbacks can customise attribute behaviour.

| Kernel | Threading |
|---|---|
| Parasolid | Declared [fully thread-safe in V23](https://www.digitalengineering247.com/article/siemens-plm-software-delivers-parasolid-v23) (2010). SMP is used selectively. [V39](https://blogs.sw.siemens.com/plm-components/parasolid-v39-0-advancing-the-future-of-geometry-modeling/) (August 2026) was still adding enquiry functions that can run beside other operations, and saving partitions in parallel needs locks |
| ACIS | [Thread-safe since R20](https://blog.spatial.com/3d-acis/seven-years-thread-safe-3d-acis-modeler) (2009) on separate history streams, using thread-local state. Six threads facet one body only 2 times faster. Separate bodies reach 6 to 7 times |
| C3D | [Per-thread caches](https://c3dlabs.com/blog/products/multithreading-yes-how-to-use-the-c3d-kernel-in-multithreaded-applications/) that the application must switch on and off around parallel code |

So safe calls are not the same as calls that run at once: 16 years separate those two Parasolid releases.

## 6. Facets and lattices

Convergent modelling adds the facet mesh as a [new surface type](https://www.plm.automation.siemens.com/media/global/zh/siemens_parasolid_with_convergent_modeling_fact_sheet_tcm60-70396.pdf) inside the ordinary B-rep. Siemens says almost all modelling functions had to be redeveloped for it. Mixed bodies [first supported](https://blogs.sw.siemens.com/plm-components/parasolid-v32-0-release-highlights/) only planes, cylinders and spheres.

Lattices arrived in [V32.1](https://blogs.sw.siemens.com/plm-components/parasolid-v32-1-release-highlights/) as a geometry type made of rods and balls. V39 adds implicit geometry support.

## 7. Testing and reliability

- Siemens runs [2.5 million integration tests every 24 hours](https://www.plm.automation.siemens.com/media/global/ja/parasolid_deliver_quality_components_in_the_drive_for_success_white_paper_tcm57-76028.pdf) on all platforms, and 130 million per version over a six-month release. Every fixed customer fault becomes a permanent test.
- A 2023 CIMdata paper hosted by Siemens gives [4 million tests and 150 billion API calls a night](https://blogs.sw.siemens.com/wp-content/uploads/sites/10/2023/05/CIMdata_Whitepaper_Siemens_PLM_Components.pdf) on more than 200 machines, with 100% code coverage.
- A tool picks the most relevant tests to run before a change is submitted.
- No vendor publishes a failure rate. I found none for any kernel.

## 8. Patents

This is a reading list, not legal advice. Status and dates are Google Patents estimates for the US only, and I read first claims rather than full files. The search was cut short by rate limits, so it is not a clearance.

### In force

| Patent | First claim, in short | Estimated expiry |
|---|---|---|
| [US12645851](https://patents.google.com/patent/US12645851B2/en) Siemens. The number was checked against the [copy of the patent office](https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/12645851) | Mesh and classic regions in one object, passing offset, shell or thicken changes between them without converting the mesh, **and** keeping a standalone copy outside the kernel. This is the only independent claim | Feb 2038 |
| [US12592041](https://patents.google.com/patent/US12592041B2/en) Siemens | Extending a mixed mesh and classic sheet | Dec 2041 |
| [US12730941](https://patents.google.com/patent/US12730941B2/en) Siemens | Boundary faces plus a procedural microstructure made real on demand | Nov 2042 |
| [US8896597](https://patents.google.com/patent/US8896597B2/en) Siemens | Direct editing that finds geometric relations, sorts rigid from non-rigid and solves them | May 2032 |
| [US8983804](https://patents.google.com/patent/US8983804B2/en), [US8983805](https://patents.google.com/patent/US8983805B2/en) Dassault | Replaying a boolean in a history tree by reusing old face-pair intersections and computing only new pairs (first claim of US8983804) | Sep 2032, Sep 2033 |
| [US8854367](https://patents.google.com/patent/US8854367B2/en) Dassault | A boolean on closed triangle meshes by splitting triangles into facets | Dec 2032 |
| [US10614256](https://patents.google.com/patent/US10614256B2/en) University of Texas | Rebuilding surfaces around a model-space trim curve for watertight joins | Feb 2037 |
| [US10621781](https://patents.google.com/patent/US10621781B2/en) Autodesk | Filling a blend region by mapping trim curves onto a sphere | Nov 2036 |

US8983804 matters most to us, because caching face-pair intersections across replays is the obvious way to speed up history. Get advice before building it.

### Expired or lapsed

- [US5649084](https://patents.google.com/patent/US5649084A/en): computing boolean edge points and surface tracks separately, then moving, merging or splitting points until they agree.
- Blends: [US6133922](https://patents.google.com/patent/US6133922A/en) fits a blend face into a solid and removes edges it swallows, [US5774359](https://patents.google.com/patent/US5774359A/en) rolls on a boundary, and [US7236168](https://patents.google.com/patent/US7236168B2/en) removes blend chains.
- [US6618851](https://patents.google.com/patent/US6618851B1/en) and [US6543006](https://patents.google.com/patent/US6543006B1/en): undo by memory state and page protection.

Jackson's 1995 paper is prior art for tolerant modelling. I found no patent on that method. An older Siemens paper calls its test selection tool ["patent-pending"](https://www.plm.automation.siemens.com/de_de/Images/9340_tcm73-50201.pdf). I could not find that patent.

## 9. Weaknesses and complaints

- **Missing cases.** Shapr3D, a Parasolid licensee, says robust kernels carry [hundreds or thousands of topology-change variants](https://www.shapr3d.com/content-library/what-is-b-rep) per operation, and an operation fails when its variant is missing. It argues that a new kernel cannot catch up without customer data.
- **Weak errors.** When an offset boolean failed, the best answer an Onshape forum user got was that Parasolid was [likely unable to resolve a manifold body](https://forum.onshape.com/discussion/12213/boolean-with-offset-does-not-work-on-complicated-fillet-surfaces).
- **Unchecked output.** Siemens support says NX [does not turn on the face-face self-intersection check](https://support.sw.siemens.com/en-US/okba/PL8715302/Chamfer-and-Edge-Blend-creates-new-incorrect-surfaces-on-a-hollow-body/index.html) during blend and chamfer, which can give an invalid result. I read this in a search extract, not on the page.
- **Size.** Onshape staff blame Parasolid for the [500 m limit from the origin](https://forum.onshape.com/discussion/13932/why-the-size-limit) (search extract).
- **Speed.** Allen puts a typical operation at about a second and a large replay at 17 minutes, and asks for 100 times more. His paper is undated, probably 2008 or 2009.

## What Heartwood should take from this

1. **Use one general topology.** Body, region, shell, face, loop, fin, edge and vertex, with solid, sheet and wire as checked restrictions. A kernel for solids alone can do with two uses for each edge, because every solid can be stored that way ([note 08](08-theory-solids.md)).
2. **Store recipes.** Keep intersection curves, blends, blend boundaries and offsets procedural. Treat any B-spline as a cache with a recorded error bound that can be rebuilt. Never let a cache decide topology.
3. **Split curves at terminators.** Make "no singular point inside an intersection curve" a checked invariant.
4. **Put tolerances on edges, vertices and faces.** Finish what Jackson left open: use face tolerances to skip near-coincident intersections, cap growth per operation, and report every enlargement to the caller.
5. **Imprint in dimension order.** Pass a table of matched entities down to face-face intersection so that it never recomputes a known curve. Expose imprint, merge and select as public calls. Build sewing from the same code.
6. **Make cost follow the change.** Keep a bounding volume tree on each body and update it in place. Add a test that drills hole 1,000 in a plate and fails if it takes more than twice as long as hole 10.
7. **Add prepare and retry as a separate, reported step.** The first attempt never guesses. A retry may snap near-coincident faces, and it returns a list of what it moved.
8. **Treat overflow as a change of support.** Use one spine solver over offsets of surfaces, edges and vertices, where edges and vertices are zero-radius blends.
9. **Make bodies immutable snapshots.** Share unchanged entities between versions. Undo becomes keeping an old root, and reads need no locks. Return a created, changed, split, merged and deleted map from every operation.
10. **Run differential tests from the start.** Replay long operation sequences, not single calls. Check the changed entities for validity after every step. Publish the failure rate, since no vendor does.
11. **Benchmark in public.** Aim first for 20 times Open CASCADE on a multi-body NURBS assembly, then 1 to 2 ms per operation on work like C2. Ask the paper's authors for the models.
12. **Treat a mesh as a surface type from the start.** This avoids Siemens' rewrite. Have US12645851 reviewed before shipping mixed offset or shell.

## Constraints everyone accepts that may be false

- **"The model must fit in a 1 km box."** This follows from one absolute precision in world coordinates. A local origin per body, or fixed-point coordinates, would remove it.
- **"You need 30 years of customer files."** Edge cases can be generated. Fuzzing around tangency and coincidence, checked by exact arithmetic, may find in weeks what support tickets took decades to find. This is our main bet and it is unproven.
- **"Each topology change needs its own code."** That may come from patching bodies in place. Building the local arrangement and selecting cells could cover most cases with one path.
- **"Exact arithmetic is too slow."** Jackson rejected it in 1995 because the numbers grow. Filtered predicates run exact code only when floating point is unsure. Bad imports still need tolerances.
- **"One boolean cannot be made parallel."** ACIS got 2 times from six threads by refactoring serial code. Face pairs are independent when the inputs are immutable.
