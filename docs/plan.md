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
6. **One tolerance of 1e-7 mm, and bodies within 10 km.** Tolerances per edge, as in other kernels, make results depend on history. Farther out than 10 km, double precision has no room for this tolerance.
7. **Bodies share memory.** Copies share chunks and only changed parts are written anew. This makes undo cheap and booleans on large bodies fast. Flat arrays were about three times faster to walk in the research, but every change would copy them whole.
8. **An audit that shares no code path with the kernel's inside test.** It uses solid angles, so that a mistake in one shows in the other.
9. **Own mathematical functions from `libm`.** The functions of the platform differ in the last digit, and then the same model could come out differently on two machines.
10. **Contact without crossing gives no edge.** Where two surfaces touch along a curve and neither passes through the other by more than the tolerance, the boolean treats them as not meeting. This is what the exact surfaces did from the start.
11. **Offsets and shells do not go through a mesh.** US patent 12,645,851 covers a way to pass offsets and shells between mesh and exact regions of one solid.
12. **Claude does all the work and all reviews.** The review rules ask for reviewers from three companies. The user asked for Claude only in this project, so the council has separate Claude reviewers who did not write the code.
13. **Where a free-form surface ends, the comparison ends.** Free-form surfaces reach a little past their border, so that crossings with an edge are found safely. Two pieces of one surface go different ways out there. So the search and the test for equal surfaces stop just past the border. The other way was to keep no reach at all, which made crossings close to an edge unsafe. Faces on two such pieces are not joined into one after a union, because neither piece is large enough for both.
