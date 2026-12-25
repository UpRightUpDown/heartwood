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
8. Drawings: the edges and outlines of a body from a direction, cut into visible and hidden parts.

Not in this version: assemblies, sheet metal, dimensions on drawings, sheet and wire bodies, and IGES.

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
| Own file format | built |
| Fillets and chamfers | in progress |
| Shells, offsets, draft, direct edits | in progress |
| Splines in profiles, lofts, curved sweeps, helices | in progress |
| Distance and clash between solids, sections and splits by a plane | built |
| Distance from an edge to its face in imported parts | in progress |
| Repairs from the first review of all areas | in progress |
| Comparison with the theory | read and written down, repairs in progress |
| Placed copies | built in the kernel, to be added to C and Python |
| A list of what an operation did to each face | built, to be connected to the operations |
| Drawings with outlines and hidden lines | in progress |
| From a sketch of loose curves to closed profiles, and offsets in the plane | in progress |
| Reader for Parasolid's published file format | in progress, if its terms allow one |
| Speed and size of the WebAssembly build, against other kernels in the browser | in progress |
| Random solids that are harsh on purpose, and judges that share no code with the kernel | in progress |
| A proof for the result of a boolean | in progress, as research |
| Ten thousand real parts through the reader and the operations | in progress |
| Fuzzing guided by coverage, and memory checkers | in progress |
| Accuracy of each numerical function against high precision | in progress |
| Limits on time | planned, after the parts above are merged |
| Benchmark with 88 mechanical parts | built, in `bench/parts` |
| Full benchmark on a quiet machine | a first run is done, the last run follows when all parts are merged |
| Readme, guide, instructions for agents | in progress |
| Checks, verification, security review, council, PR | not started |

Parts in progress are built on branches of their own and merged into `kernel`. All of it ships as one PR. Drawings, sketches, Parasolid files and the WebAssembly work started last (decision 24). What of them is not ready when the rest is repaired and measured ships in a second PR.

## Theory and code

Notes 08 to 15 in [research](research) hold the theory: definitions, theorems with their conditions, and proofs or the names of the papers that have them. The readers then compared each statement with the code and wrote down 84 rules, each with the function that has to keep it and the smallest input that shows a fault. This table gives the most important result of each area. The last column is brought up to date with every merge.

| Area | What the theory asks | What it showed about the code | State |
|---|---|---|---|
| [Solids](research/08-theory-solids.md) | The algebra of solids has 23 laws without exception. Four conditions decide whether a set of faces bounds a solid. | Holes that hook into each other fell into wrong regions, points on a ring got the wrong side, and `check` saw neither. | repair in progress, the laws are a random test |
| [Tolerances](research/09-theory-tolerances.md) | A quick test may only reject what is far away. Two faces become one only if every edge of both lies within the tolerance of both surfaces. A band around a curve widens with 1/sin of the angle. | Faces that differ by 2e-9 to 1e-7 mm gave wrong solids, and a small pad on a large plate drifted by 400 tolerances. | repair in progress |
| [Intersection](research/10-theory-intersection.md) | No branch is lost if each pair of cells passes a test on normals, and none is mixed up if a bound holds along the whole cubic between two nodes. | Cones with their apex on the other surface lost rulings, and contacts on rings were taken for steady after a few samples. | repair in progress, with a table of all 82 ways in which two exact surfaces can meet |
| [Splines](research/11-theory-splines.md) | Control points bound a whole piece: its box, its normals and its distance to a point. | "Not decided" was read as "turns away", and joints were judged beside the joint. | repaired |
| [Offsets, rounds, sweeps](research/12-theory-offsets.md) | A round lies between the opening and the solid, so the order of edges cannot matter. A side of a profile can vanish and come back at two moments, which have a closed form. | Eight samples along a draft missed a wall that turned inside out. A chamfer beside a hole could run around the hole. | repair in progress |
| [Volumes and tests](research/13-theory-measures.md) | Integrals along the edges are enough if one form stays smooth on the closed face. An audit proves only what its points see. | Tiny holes in large closed surfaces gave a volume of zero, and errors on rational surfaces were not estimated across the face. | repair in progress |
| [Meshes](research/14-theory-meshes.md) | Second derivatives bound how far a triangle is from its surface, and curvature sets the least number of triangles. | Cones near a tip and surfaces of high degree went up to 1.57 times beyond the chord height. | repaired, the least number of triangles is still to come |
| [Structures](research/15-theory-structures.md) | A cut that changes c of n faces can take c log n steps, and old versions cost only the paths that changed. | Several searches walked whole lists, so a drill in a plate with 196,614 faces took three times as long as in a small one. | repair in progress |

What nobody has proved is marked as such in the notes. The largest gaps are a proof that the whole boolean is right within the tolerance, and one that a mesh of a body never passes through itself. There the random tests, the check and the audit have to do.

## What the audits by other models found

GPT 6.3 Astra asked whether the reasoning is sound, and Gemini Neon whether the structure, the tests and the claims hold (decision 12). Another Claude run turned each finding into a test and ran it. These are the ones that held.

| Finding | State |
|---|---|
| A ball that lies up to 4e-4 mm off centre in the tube of a ring counts as filling the tube. | repair in progress |
| A slender cone loses its whole cut with a ball. | repaired on a branch |
| A ball of 1e-3 mm on one of 1e4 mm or more gives a wrong solid. | repaired on a branch |
| The ends of a section curve of two nearly parallel cylinders lie 1e-4 mm off. | repaired on a branch |
| A second attempt with a larger tolerance removes a sound lens elsewhere. This is a flaw of decision 5. | repair in progress |
| A free-form patch that is flat only at the points looked at counts as a plane. | repaired on a branch |
| A curve crosses a free-form plane twice and no crossing is found. | repaired on a branch |
| A spline curve that is almost zero where it is sampled hides its crossings with a plane. | repair in progress |
| The cone of normals of a long, nearly flat patch misses some normals. | repaired |
| A polynomial loses a root that lies exactly where the search cuts the interval. | repaired |
| A point on a ring far from a narrow belt of 1e-5 mm gets the wrong side. | repaired on a branch |
| Nodes may be joined in chains that are longer than the tolerance. | to be checked |
| The audit accepts an empty result for a thin plate, and two blocks that overlap by 0.01 mm. | repair in progress |
| `check` misses an outline that crosses itself. | repair in progress |
| For free-form faces, the audit and the inside test share a function, against decision 8. | repair in progress |
| Two tests let panics or errors pass. | repair in progress |
| A small file in the own format can ask for much memory, and the reader accepts numbers that make no sense. | repair in progress |
| The STEP reader can take an edge for a vertex, with a warning. | repair in progress |
| The number of points of a mesh is guessed far too low for a sheet that bends one way. | repair in progress |
| An error names a face, but not the body it belongs to. | repair in progress |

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
20. **A copy in an assembly shares its body.** `Placed` is a body and the motion that puts it in its place. Its mass and its triangles are those of the shared body, moved, and it becomes a body of its own only when an operation needs its faces. OpenCASCADE does the same inside every shape, and it placed 1,000 copies 17 times faster than Heartwood did when each copy was made at once. The other way was to hide the motion inside `Body`. Then every access to a face would have to ask whether the body has been moved yet, and these accesses are what the kernel does most.
21. **The pull request is open as a draft while the work goes on.** GitHub's machines then test every push on Linux, Windows and macOS. The other way was to open it at the end, and to learn only then what fails on a system that none of our computers has.
22. **Drawings are in the first version.** The plan left them out at first. They read bodies and change nothing, so they can be built beside everything else, and a CAD program needs them for every view that it prints. In OpenCASCADE this function is slow and loses lines. The other way was to let each program draw outlines from triangles, which are not exact and change with the mesh.
23. **Judges from outside come before the council.** The audit by another model found eleven wrong results that `check`, `audit` and all random tests had passed, because their solids had friendly sizes and because every judge trusted the same section curves. So four more searches run while the repairs go on: random solids with sizes and distances over many decades and judges that work from formulas, fuzzing that follows the coverage of the code, a comparison of each numerical function with arithmetic of 60 digits, and ten thousand parts that people drew. The other way was to let the council find such faults by reading, which finds a few of them and gives no measure of how many are left.
24. **Four parts were added late, because nothing waits for them.** Every repair of the kernel already had its builder, and there was room for more builders on machines of their own. The four parts live in new files and only read what the kernel makes: drawings (decision 22), profiles from a sketch of loose curves, a reader for the file format that Siemens has published for Parasolid, and the speed of the WebAssembly build. The reader also gives a judge that no other test has: the same models written by Parasolid itself. Sheet bodies were the other candidate. They would change the rule that each edge has exactly two uses, and so every part of the kernel, which is wrong while all of it is under repair.
