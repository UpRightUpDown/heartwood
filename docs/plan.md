# Plan

This is the plan for the first version of Heartwood, and the log of the decisions behind it. The research in [research](research) came before any kernel code. The plan itself was only written down on 24 December 2026, when most of parts 1 to 4 had been built. Until then it existed as notes and as the briefs for each part.

## What will change

The project goes from an empty repository to a solid modelling kernel that a CAD program could be built on:

1. A solid model of faces, edges and vertices with exact planes, cylinders, cones, spheres, tori and NURBS surfaces.
2. Booleans, with many tools at once, and a checker and an independent audit for every result.
3. Sweeps: extrude, draft, revolve, pipe, lofts, sweeps along curves and helices, with lines, arcs, ellipses and splines in the profile.
4. Mass properties, rays, inside tests, closest points, meshes, and STEP import and export.
5. Fillets, chamfers, shells, offsets, draft and direct edits.
6. A C interface, a Python package, a WebAssembly build and a command line.
7. Benchmarks against every open source kernel that runs on the same machine.

Not in this version: assemblies, sheet metal, drawings, sheet and wire bodies, and IGES.

## How we will know it worked

Speed and memory:

- On every benchmark case that another kernel can run, Heartwood takes at most two thirds of its time, with the same number of threads. That is what "beat by 50%" is taken to mean. It also uses at most two thirds of the memory for the same solid.
- The kernels to beat are OpenCASCADE 8 and Manifold, because they run here. SolidCore did not build. There is no licence for Parasolid or ACIS, so those can only be compared with published numbers, and the report says so.

Correctness:

- Each benchmark result has the exact volume, to a relative error of 1e-9.
- All failures of other kernels listed in the research work, in every order of the operands, turned, and far from the origin. Where one is left out, the report names it.
- Thousands of random booleans pass the checker and the audit. None gives a wrong solid. A refusal is a typed error in plain words.
- No input makes the C interface crash or run for ever.

Things a person can try:

- Install the Python package, cut a hole in a box, fillet an edge, print the volume, and write a STEP file that another CAD program opens.
- Convert a STEP file to STL with the command line.
- Open the example page in a browser and drag a hole through a part.

## Parts and where they stand

| Part | State |
|---|---|
| Geometry, topology, primitives, checker, audit | built |
| Booleans on exact surfaces | built |
| Booleans on free-form surfaces | built, with smooth contact and pieces of one surface |
| Mass properties and queries | built |
| Straight, drafted and turned sweeps, pipes | built |
| STEP, with free-form faces | built |
| Meshes | built |
| C, Python, WebAssembly, command line | built, new functions to be added when they are merged |
| Fillets and chamfers | in progress |
| Shells, offsets, draft, direct edits | in progress |
| Splines in profiles, lofts, curved sweeps, helices | in progress |
| Distance between solids, and sections by a plane | in progress |
| Full benchmark on a quiet machine | not started |
| Readme, guide, instructions for agents | not started |
| Checks, verification, security review, council, PR | not started |

Parts in progress are built on branches of their own and merged into `kernel`. All of it ships as one PR.

## Decisions

Each entry gives the choice, what else was considered, and the reason.

1. **Start from scratch in Rust.** Other ways were to port SolidCore or to wrap OpenCASCADE. The research showed that their slowness and their failures come from how they represent faces, which a port would keep. No code is copied from other projects.
2. **Licence MIT or Apache 2.0.** The LGPL of OpenCASCADE keeps some users away. This pair is usual for Rust.
3. **Faces have no seams.** Other kernels cut a cylinder along a line to make its parameters unique. Seams cause extra edges and many failures. Here a face is a surface with loops, and points are located along columns of the face.
4. **Section curves are exact.** A curve where two surfaces meet is stored as the two surfaces and a guide, and each point is solved when asked for. The usual way is a fitted spline with a tolerance, and errors then grow with every operation.
5. **Refuse rather than guess.** When the parts of a result do not fit together, a boolean tries three other tolerances and then returns an error. The other way is to return a repaired solid that may be wrong.
6. **One tolerance of 1e-7 mm for what is exact, a gap on each edge that is not, and bodies within 10 km.** Everything that the kernel makes is exact, and its edges have no gap. An edge from a file, or one that an operation had to put a little off its face, states how far it is off. The plan once had one tolerance only, because tolerances per edge make results depend on history. They do. But the edges of a file with few decimals are off all the same, and a kernel that does not know it returned wrong solids without an error. A dependence that is written down is better than one that is not. Farther out than 10 km, double precision has no room for this tolerance. The choices behind the gaps are in the section on [edges that are off their faces](#edges-that-are-off-their-faces).
7. **Bodies share memory.** Copies share chunks and only changed parts are written anew. This makes undo cheap and booleans on large bodies fast. Flat arrays were about three times faster to walk in the research, but every change would copy them whole.
8. **An audit that shares no code path with the kernel's inside test.** It uses solid angles, so that a mistake in one shows in the other.
9. **Own mathematical functions from `libm`.** The functions of the platform differ in the last digit, and then the same model could come out differently on two machines.
10. **Contact without crossing gives no edge.** Where two surfaces touch along a curve and neither passes through the other by more than the tolerance, the boolean treats them as not meeting. This is what the exact surfaces did from the start.
11. **Offsets and shells do not go through a mesh.** US patent 12,645,851 covers a way to pass offsets and shells between mesh and exact regions of one solid.
12. **Claude does all the work and all reviews.** The review rules ask for reviewers from three companies. The user asked for Claude only in this project, so the council has separate Claude reviewers who did not write the code.
13. **Where a free-form surface ends, the comparison ends.** Free-form surfaces reach a little past their border, so that crossings with an edge are found safely. Two pieces of one surface go different ways out there. So the search and the test for equal surfaces stop just past the border. The other way was to keep no reach at all, which made crossings close to an edge unsafe. Faces on two such pieces are not joined into one after a union, because neither piece is large enough for both.

## Edges that are off their faces

A file gives its numbers to so many digits, and that alone moves faces off their edges. A block whose edges are rounded, saved with six decimals, has gaps of about 5e-7 mm. Before, a boolean on it lost corners of the cut without a word and returned a solid that could be wrong by a thousand cubic millimetres.

### What a body has to meet

The conditions go back to Jackson, Segal, and Qi and Shapiro. `tests/loose_conditions.rs` has a test for each.

1. The radius of a vertex is at least the gap of every edge that ends there.
2. The gap holds along the whole edge, and not only at the places that are looked at.
3. Two edges, or an edge and a vertex, reach into each other only where they meet.
4. Two things meet within the sum of what both may be off, and not within the larger one.
5. A point as close to an edge as its gap is on that edge, so no ray slips through between two faces.
6. A gap at one edge does not blur what is elsewhere.
7. When a gap has to grow, the edge says so, and it does not grow into what it does not meet.
8. Gaps grow with the body, and a turn or a move leaves them alone.
9. What is good as it is stays as it is.

### Choices

- **The gap is on the edge.** It travels with the shared geometry of the edge, so a boolean hands it on without extra work, and an exact body pays eight bytes per edge. One number for each body was the other way. It is simpler, but a gap of 1e-3 at one edge would then make a hole of 5e-4 elsewhere vanish. A number for each face was left out as well: what a face is off shows at its edges.
- **A loose edge is three gaps wide.** The curve and the ends of both faces are within two gaps of each other. A decision that asks the curve can only agree with one that asks a face if it leaves more than that. So everything within three gaps touches the edge, and the rest is clearly on one side. With one gap, two tests of the same contact gave different answers.
- **Contacts are measured between curves.** Where a loose edge comes close to another edge, the contact is where the two curves are closest, half way between them. The other way is to take the place where the edge goes through a face. That place is different for each face, and at a shallow angle it is far away.
- **How far a crossing can stray is worked out.** Take a point that is off two surfaces by `h` in all. The curve in which they meet is at most `1.5 h · 2 / (slope at the point + slope at the curve)` away, where the slope is the sine between the surfaces. This is exact for surfaces that part like a parabola, and where they touch it is twice what the slope at the curve alone gives. A fixed multiple of the gap was the fault that this work began with: the kernel looked for corners within three tolerances of the curve. A corner on a loose edge is at least a gap away from it, and at an angle of ten degrees six times that.
- **A lost cut is an error.** When a piece of a cut ends inside a face, both of its sides must be the same, and an edge that goes through a face is inside on one side of it only. These two rules need no tolerance, and they catch faults of other kinds as well. Before, such pieces were taken away without a word.
- **Flush faces count as one, but do not always become one.** Two faces that lie in each other up to the gaps of the edges they have to do with have nothing between them. They only become one face when every edge stays as close to its face as it says. Otherwise both stay and an edge between them. The other way was to let the gap grow until it fits, which moves large faces after small ones, a little further with each operation.
- **An operation is refused when a gap would grow into a neighbour.** The error names the edge. Segal merges the two instead. His result is always valid, but one of his models ended as a single point.
- **A line that passes a loose edge closer than its gap decides nothing.** Rays, point tests and cells take another line. The first try was to call a hit beside a face doubtful, with a width that depends on the angle. Near an edge that left no line at all, and a line between two smooth faces crosses neither of them.
- **Volumes close the slits.** The integrals over a face run along its edges. Short links join edges that do not meet at a corner, and thin strips join a face to the curve of a loose edge. Without them the volume depends on the point that it is measured from. Exact bodies skip both.
- **Meshes allow a face what its rim is off.** No triangle at the rim can be closer than the rim. Without that, faces of a rounded part fell back to overlapping triangles when the mesh was finer than the gap.
- **Import does not undo the rounding.** One could look for the smallest change of all surfaces that makes them touch exactly again. For a block with rounded edges that works. In general it is a system of equations that can contradict itself, and the gaps are needed for those parts anyway. It can be added later as a step before the gaps are measured.
- **Less than 1e-8 mm is no gap.** That is a tenth of the tolerance. Files with nine or more decimals stay exact this way, and take the shorter ways through the kernel.
