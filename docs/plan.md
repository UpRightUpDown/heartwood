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
- The kernels to beat are OpenCASCADE 8 and Manifold, and every other open source kernel that runs here, such as springrep. SolidCore did not build. There is no licence for Parasolid or ACIS, so those can only be compared with published numbers, and the report says so.
- Time is measured twice: from start to end, and as the sum over all processor cores. A program that is only faster because it uses more cores is not more efficient.

Correctness:

- Each benchmark result has the exact volume, to a relative error of 1e-9.
- All failures of other kernels listed in the research work, in every order of the operands, turned, and far from the origin. Where one is left out, the report names it.
- Thousands of random booleans pass the checker and the audit. None gives a wrong solid. A refusal is a typed error in plain words.
- No input makes the C interface crash or run for ever.

Things a person can try:

- Install the Python package, cut a hole in a box, fillet an edge, print the volume, and write a STEP file that another CAD program opens.
- Convert a STEP file to STL with the command line.
- Open the example page in a browser and drag a hole through a part.

The code has to agree with the theory it rests on. Eight areas of theory are read from the original papers, and each statement is compared with the code. The table under "Theory and code" shows the result. Every mismatch gets an input that shows it, a repair and a test.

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
| Own file format | built in the kernel, to be added to C, Python and the command line |
| Fillets and chamfers | in progress |
| Shells, offsets, draft, direct edits | in progress |
| Splines in profiles, lofts, curved sweeps, helices | in progress |
| Distance and clash between solids, sections and splits by a plane | built in the kernel, to be added to C, Python and the command line |
| Distance from an edge to its face in imported parts | in progress |
| Repairs from the first review of all areas | in progress |
| Comparison with the theory | in progress |
| Placed copies, a list of what an operation did to each face, limits on time | planned, after the parts above are merged |
| Benchmark with 88 mechanical parts | built, in `bench/parts` |
| Full benchmark on a quiet machine | a first run is done, the last run follows when all parts are merged |
| Readme, guide, instructions for agents | in progress |
| Checks, verification, security review, council, PR | not started |

Parts in progress are built on branches of their own and merged into `kernel`. All of it ships as one PR.

## Decisions

Each entry gives the choice, what else was considered, and the reason.

1. **Start from scratch in Rust.** Other ways were to port SolidCore, to wrap OpenCASCADE, or to build on springrep, a newer Rust kernel. The research showed that the slowness and the failures of the first two come from how they represent faces, which a port would keep. Springrep is the strongest open rival. It builds a new body for each operation and first moves faces that lie within 1e-6 mm of each other onto one another. Heartwood shares what did not change (decision 7) and moves nothing, and both of these reach into every part of a kernel. No code is copied from other projects.
2. **Licence MIT or Apache 2.0.** The LGPL of OpenCASCADE keeps some users away. This pair is usual for Rust.
3. **Faces have no seams.** Other kernels cut a cylinder along a line to make its parameters unique. Seams cause extra edges and many failures. Here a face is a surface with loops, and points are located along columns of the face.
4. **Section curves are exact.** A curve where two surfaces meet is stored as the two surfaces and a guide, and each point is solved when asked for. The usual way is a fitted spline with a tolerance, and errors then grow with every operation.
5. **Refuse rather than guess.** When the parts of a result do not fit together, a boolean tries again with finer tolerances, down to a hundredth of the usual one, and then returns an error. It never tries a coarser one. The first version did, with ten and a hundred times the tolerance. That settled the doubtful contact, but it also dropped sound features elsewhere, such as a lens 8e-7 mm thick, and nothing in the result showed it. A finer tolerance loses nothing. At worst it keeps faces apart that agree within 1e-7 mm, and a skin thinner than that stays between them. It also refuses less: of 4,368 random contacts that were in doubt at the usual tolerance, 501 are refused with the finer steps, and 587 were refused before. Other ways were to return a repaired solid that may be wrong, or to change the tolerance only for the contacts in doubt. The second would avoid the skin, but every measurement would need a tolerance of its own.
6. **One tolerance of 1e-7 mm, and bodies within 10 km.** Tolerances per edge, as in other kernels, make results depend on history. Farther out than 10 km, double precision has no room for this tolerance.
7. **Bodies share memory.** Copies share chunks and only changed parts are written anew. This makes undo cheap and booleans on large bodies fast. Flat arrays were about three times faster to walk in the research, but every change would copy them whole.
8. **An audit that shares no code path with the kernel's inside test.** It uses solid angles, so that a mistake in one shows in the other.
9. **Own mathematical functions from `libm`.** The functions of the platform differ in the last digit, and then the same model could come out differently on two machines.
10. **Contact without crossing gives no edge.** Where two surfaces touch along a curve and neither passes through the other by more than the tolerance, the boolean treats them as not meeting. The rule in full: take the strip of one surface that lies within the tolerance of the other. A connected part of the strip that borders on both sides of the other surface is a crossing, one that borders on one side only is a contact, and one without a border is a shared surface. A crossing in this sense is still there after any change of the surfaces smaller than the tolerance, which follows from the theory of well groups (Edelsbrunner, Morozov and Patel). The other way was to look at the critical points of the distance, but rounding can make and remove those in any number.
11. **Two patents are avoided.** US patent 12,645,851 covers a way to pass offsets and shells between mesh and exact regions of one solid, so offsets and shells here do not go through a mesh. US patent 8,983,804 runs until 2032 and covers replaying a history of modelling steps from stored partial results. Heartwood keeps no history of steps and leaves replay to the program that uses it.
12. **Claude builds, and other models judge the whole.** The first rule was Claude only. The user changed it on 24 December 2026, because Claude has habits of its own that other models should look for. Claude does the building, the repairs, the reading of theory and the reviews of single branches. GPT 6.3 Astra and Gemini Neon each look over the whole project once while it is being built, and both sit on the council that reviews the PR, beside a Claude reviewer who wrote none of the code. Between those, they are asked only when a decision about the foundation is open. The other way was to have all three review each branch, which would spend their time on details. This holds until 3 January 2027, 4 pm Pacific. After that, the usual rules for reviews apply again.
13. **Where a free-form surface ends, the comparison ends.** Free-form surfaces reach a little past their border, so that crossings with an edge are found safely. Two pieces of one surface go different ways out there. So the search and the test for equal surfaces stop just past the border. The other way was to keep no reach at all, which made crossings close to an edge unsafe. Faces on two such pieces are not joined into one after a union, because neither piece is large enough for both.
14. **A moved body keeps the numbers of its faces and shares its surfaces.** `transformed` changes each table in place, and a free-form surface that several faces and curves use is moved once. The first version built a new body, which numbered the faces anew and copied a shared surface for every use.
15. **Reviewers repair what they found.** The first review of each area ended in a report with inputs that fail. The repairs go to a builder with that report, and for free-form surfaces to the reviewer. The final council has reviewers who wrote none of the code (decision 12).
16. **The parts benchmark is a part of the repository.** Boxes and cylinders alone would favour a kernel that is made for them. The 88 parts in `bench/parts` are drawn like real ones: gears, housings, heat sinks, engraved plates. Each is built in the same steps by every kernel.
17. **A file format of its own, beside STEP.** STEP loses the numbers and tags of faces and turns exact section curves into splines, so a program could not close a model and go on the next day. Heartwood's own files bring back every bit. They hold many versions of a body and store what versions share once, so saving after a small change adds only that change to the end of the file. Other ways were a text format, which people can read but which is larger and slower, and writing each version whole.
18. **A check refuses functions of the platform.** Decision 9 was a rule in prose, and three places broke it. Clippy now refuses `f64::sin` and its like in the kernel and in the STEP crate.
19. **Fingerprints prove that results are the same bits.** `heartwood-bench digest` prints a hash for 9,000 results: bodies in the own file format, masses, meshes, distances, sections and STEP files. Every system in the checks on GitHub has to print the same lines, with one thread and with all. The other way was a stored value in the repository, but every better algorithm would change it, and then nobody looks at why.
