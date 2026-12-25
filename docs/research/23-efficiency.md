# Where the instructions and the bytes go

Research note 23, December 2026. It compares the memory of Heartwood with that of the other kernels, says what a cut has to do at least and what the code does, and lists what was changed. [Note 06](06-performance.md) has the machine side, [note 15](15-theory-structures.md) the bounds, and [note 07](07-baselines.md) the times.

Nothing here is a time. Instructions, allocations and bytes are the same on a busy computer, and nearly the same from run to run: hash tables with random seeds move some counts by up to 0.6%. A gain in instructions is not the same gain in time.

**In short.** One more hole in a plate with 1024 holes now takes 0.91 million instructions instead of 2.81 million. To drill those 1024 holes one after another takes 578 million instead of 1,484 million, and all at once 173 million instead of 212 million. The time of these steps grew with the number of holes that were there before, and most of that growth was work whose answer was known or was never used. What an operation leaves behind shrank by up to 44%: 14% for a hole in a block, 31% for two crossing rods that are united, 41% for a wall of 400 boxes. Small solids with flat faces gained nothing in instructions. C14 takes 1 to 3% more and up to 8% more allocations, which is the price of the smaller tables. The three mechanical parts are within 2.5% of where they were.

Against the others, the peak is where it should be: Heartwood needs more than two thirds of the best exact kernel in 15 of 110 cases, and those are two small Menger sponges, a stack of 27 boxes, triangles, queries on many points and rays, an assembly, and files. The size of a finished body is not. It is behind in 63 of 110 cases beside its operands and in 65 of 103 on its own. Most of that comes from the size of the records, and not from waste of the kind that this note removes.

## How it was measured

- **Instructions**: `valgrind --tool=callgrind` on a release build with one thread, only inside the timed part of a case. What the compiler inlined counts for the function it was inlined into.
- **Allocations, peak and kept bytes**: `heartwood-bench count CASE`, an allocator that counts. The peak is that of the bytes the kernel asked for, above what was there before. "Kept" holds what the operation left behind, also what it noted in its operands.
- **Copied bytes**: `valgrind --tool=dhat --mode=copy`, which sees `memcpy` and `memmove`. Copies that the compiler writes as plain moves are not in it, so it is a lower bound.
- **How often a step runs**: a build with little inlining, counted once with and once without the operation. The difference is the operation.

To repeat it:

```sh
cargo build --release -p heartwood-bench -p heartwood-capi
python bench/efficiency.py                        # instructions, allocations, copies
target/release/heartwood-bench count C1 C5        # allocations and bytes
python bench/baselines/rivals.py ../rivals        # builds the other kernels
python bench/memory_table.py --rivals ../rivals --out memory.json
python bench/memory_table.py --table memory.json  # the table below
```

"Before" is `booleans-preview` with `kernel` and `t3/fair-benchmark`, commit 537957b. One number of that version was too small at first: with one thread, two steps of large booleans were still handed to a thread of the pool, where callgrind did not count them. So "before" in the table of the start and the end is the start with this one repair, which changes nothing else.

## Memory against the others

Measured on Linux with 23 other kernels: 13 exact ones in Rust, OpenCASCADE, SolveSpace, and as kernels for triangles Manifold, CGAL (corefinement and Nef polyhedra), geogram, libigl and Cherchi's method. SISL and GoTools have no solids and join only C28. All kernels that `kernels.json` names could be built here, after small repairs of the bridges to CGAL and SolveSpace. [The numbers of every kernel](23-efficiency-memory.md) are in a file of their own.

**How each number is measured, and whether that is fair.**

- *Peak* is how much the resident memory of the process grows at most while the operation runs for the first time in a process of its own. The system counts it, so no kernel can help itself. Before the operation, free memory goes back to the system. On Linux that did not happen until now, and a kernel that had freed much before seemed to need nothing. It is fair for large operations. For small ones it is coarse: memory comes in pages of 4 kB, and what is left in a page that is already there costs nothing. So two peaks below 0.25 MB are not compared.
- *Added* is what each of up to 100 further results adds to the heap while the operands are still there. It favours kernels whose results share parts with the operands, as a history of a model does. It is fair for all that use the heap of the system, and we checked that all but SolveSpace do. SolveSpace brings its own allocator, so its two numbers for results are left out. OpenCASCADE keeps the triangles of C15 in the solid that it was asked about, so its numbers there are too small. Where a case returns a number or a list, such as C16, C19 and C21, this is only what is left over.
- *Alone* is the same with new operands for each result, which are freed. brepkit and remus keep every solid in a store that only grows, so their numbers here hold the operands as well. A program can avoid that with a store for each part.
- *Right answers only.* A case counts for a kernel only if its answer was right in `bench/baselines/results`, or here where there are no results yet (next.BREP, SolidCraft, remus, vcad and monstertruck). Kernels for triangles use 128 sides for a circle, so they do another job wherever something is round.
- `kept` of Heartwood in the tables further down also counts what an operation notes in its operands. The numbers here do not, as the operands are asked only once.

Bold means that Heartwood needs more than two thirds of the best rival.

| Case | Peak in MB | exact | mesh | Added in kB | exact | mesh | Alone in kB | exact | mesh |
|---|---:|---|---|---:|---|---|---:|---|---|
| C1 | 0.000 | 0.025 springrep 2.6.1 | 0.34 Manifold 4.0.0 | **3.80** | 3.95 arris 0.15.0 | 25.5 Cherchi et al. (7bd6c26) | **9.79** | 5.33 anvil-brep 0.2.0 | 25.4 Cherchi et al. (7bd6c26) |
| C2 | 0.020 | 0.016 anvil-brep 0.2.0 | 0.000 CGAL 6.2.1 corefinement | **17.0** | 8.79 arris 0.15.0 | 0.99 Cherchi et al. (7bd6c26) | **22.7** | 9.88 anvil-brep 0.2.0 | 0.96 Cherchi et al. (7bd6c26) |
| C3 | 0.078 | 0.008 anvil-brep 0.2.0 | 0.000 libigl 2.6.3 | **8.35** | 6.17 OpenCASCADE 8.0.1 | 1.50 libigl 2.6.3 | **15.2** | 9.49 anvil-brep 0.2.0 | 1.20 libigl 2.6.3 |
| C4/N4/seq | 0.053 | 0.46 anvil-brep 0.2.0 | 5.40 Manifold 4.0.0 | **31.0** | 25.4 anvil-brep 0.2.0 | 1,761 Manifold 4.0.0 | **37.1** | 20.8 anvil-brep 0.2.0 | 1,754 Manifold 4.0.0 |
| C4/N4/multi | 0.27 | 0.71 springrep 2.6.1 | 7.17 Manifold 4.0.0 | **31.3** | 30.4 brepkit 4.12.12 | 396 Cherchi et al. (7bd6c26) | **37.1** | 37.4 cad-kernel 0.42.1 | 395 Cherchi et al. (7bd6c26) |
| C4/N10/seq | 0.49 | 2.36 OpenCASCADE 8.0.1 | 33.1 Manifold 4.0.0 | **186** | 209 cad-kernel 0.42.1 | 10,951 Manifold 4.0.0 | **192** | 204 cad-kernel 0.42.1 |  |
| C4/N10/multi | 1.31 | 3.86 brepkit 4.12.12 | 45.6 Manifold 4.0.0 | **187** | 146 brepkit 4.12.12 | 10,951 Manifold 4.0.0 | 193 | 307 brepkit 4.12.12 | 10,950 Manifold 4.0.0 |
| C4/N32/seq | 3.96 | 1,260 remus 2026.2.2 |  | 1,882 | 1,405,263 remus 2026.2.2 |  |  |  |  |
| C4/N32/multi | 10.3 | 32.1 brepkit 4.12.12 | 496 Manifold 4.0.0 | **1,880** | 1,626 brepkit 4.12.12 | 112,091 Manifold 4.0.0 | 1,886 | 2,950 brepkit 4.12.12 |  |
| C5 | 0.16 | 4.94 OpenCASCADE 8.0.1 | 188 Manifold 4.0.0 | 57.6 | 441 OpenCASCADE 8.0.1 | 112,198 Manifold 4.0.0 | 1,887 | 6,663 brepkit 4.12.12 |  |
| C6/common | 0.000 | 0.000 springrep 2.6.1 | 0.82 Manifold 4.0.0 | **7.94** | 4.00 brepkit 4.12.12 | 46.6 Cherchi et al. (7bd6c26) | **8.07** | 4.87 anvil-brep 0.2.0 | 45.9 Cherchi et al. (7bd6c26) |
| C6/fuse | 0.13 | 0.041 springrep 2.6.1 | 1.28 Manifold 4.0.0 | **8.61** | 6.00 anvil-brep 0.2.0 | 71.2 Cherchi et al. (7bd6c26) | **12.1** | 5.30 anvil-brep 0.2.0 | 70.8 Cherchi et al. (7bd6c26) |
| C7 | 0.14 | 0.21 SolveSpace (1afc496) | 1.18 Manifold 4.0.0 | **22.1** | 18.3 brepkit 4.12.12 | 60.7 Cherchi et al. (7bd6c26) | **26.2** | 19.1 brepkit 4.12.12 | 60.4 Cherchi et al. (7bd6c26) |
| C8/sphere-box | 0.033 | 0.008 springrep 2.6.1 | 2.60 Manifold 4.0.0 | **6.53** | 4.01 anvil-brep 0.2.0 | 347 Cherchi et al. (7bd6c26) | **6.36** | 3.64 anvil-brep 0.2.0 | 346 Cherchi et al. (7bd6c26) |
| C8/sphere+sphere | 0.13 | 0.008 springrep 2.6.1 | 4.94 Manifold 4.0.0 | **4.04** | 3.14 anvil-brep 0.2.0 | 1,026 libigl 2.6.3 | **4.09** | 2.84 anvil-brep 0.2.0 | 1,027 libigl 2.6.3 |
| C8/cone-cylinder | 0.13 | 0.25 SolveSpace (1afc496) | 0.56 Manifold 4.0.0 | **11.3** | 15.5 brepkit 4.12.12 | 44.4 Cherchi et al. (7bd6c26) | 13.5 | 20.6 brepkit 4.12.12 | 42.1 Cherchi et al. (7bd6c26) |
| C8/torus-box | 0.000 | 0.004 springrep 2.6.1 | 8.06 CGAL 6.2.1 corefinement | **5.53** | 2.79 brepkit 4.12.12 | 607 Cherchi et al. (7bd6c26) | **5.64** | 2.75 anvil-brep 0.2.0 | 602 Cherchi et al. (7bd6c26) |
| C8/torus*cylinder | 0.16 | 0.34 SolveSpace (1afc496) | 2.27 Manifold 4.0.0 | **31.7** | 13.5 brepkit 4.12.12 | 58.0 Cherchi et al. (7bd6c26) | **31.4** | 15.4 brepkit 4.12.12 | 57.1 Cherchi et al. (7bd6c26) |
| C9/L1/seq | 0.20 | 0.13 anvil-brep 0.2.0 | 0.053 geogram 1.10.2 | **46.2** | 29.8 anvil-brep 0.2.0 | 8.23 libigl 2.6.3 | **51.9** | 29.1 anvil-brep 0.2.0 | 7.93 libigl 2.6.3 |
| C9/L1/multi | **0.40** | 0.21 arris 0.15.0 | 0.090 geogram 1.10.2 | **46.1** | 40.3 cad-kernel 0.42.1 | 22.5 Manifold 4.0.0 | **51.8** | 36.9 cad-kernel 0.42.1 | 21.1 Manifold 4.0.0 |
| C9/L2/seq | **1.36** | 1.85 anvil-brep 0.2.0 | 0.96 Manifold 4.0.0 | **694** | 290 anvil-brep 0.2.0 | 200 libigl 2.6.3 | **700** | 289 anvil-brep 0.2.0 | 269 Manifold 4.0.0 |
| C9/L2/multi | **2.21** | 3.50 arris 0.15.0 | 1.38 Manifold 4.0.0 | **686** | 530 cad-kernel 0.42.1 | 279 Manifold 4.0.0 | **692** | 512 cad-kernel 0.42.1 | 275 Manifold 4.0.0 |
| C9/L3/seq | **15.0** |  | 14.4 Manifold 4.0.0 | **12,090** |  | 4,439 Manifold 4.0.0 | **12,099** |  | 4,425 Manifold 4.0.0 |
| C9/L3/multi | **30.8** | 169 remus 2026.2.2 | 37.6 Manifold 4.0.0 | **11,794** | 18,792 OpenCASCADE 8.0.1 | 4,629 Manifold 4.0.0 | **11,794** |  | 4,629 Manifold 4.0.0 |
| C10/tangent-hole | 0.053 | 0.090 SMLib (smlib-rs) | 0.33 Manifold 4.0.0 | **9.53** | 11.2 brepkit 4.12.12 | 38.6 libigl 2.6.3 | **13.0** | 13.2 cad-kernel 0.42.1 | 37.8 libigl 2.6.3 |
| C10/tangent-boss | 0.000 | 0.033 springrep 2.6.1 | 0.30 Manifold 4.0.0 | **7.20** | 4.05 arris 0.15.0 | 19.6 libigl 2.6.3 | **12.0** | 7.60 anvil-brep 0.2.0 | 19.2 libigl 2.6.3 |
| C10/cyl+cyl-tangent | 0.049 | 0.041 SMLib (smlib-rs) | 0.19 CGAL 6.2.1 corefinement | **7.34** | 1.60 arris 0.15.0 | 37.4 libigl 2.6.3 | **8.59** | 4.79 anvil-brep 0.2.0 | 37.2 libigl 2.6.3 |
| C10/cyl-cyl-inner-tangent | 0.000 | 0.037 SMLib (smlib-rs) | 0.47 Manifold 4.0.0 | **6.09** | 4.37 OpenCASCADE 8.0.1 | 74.1 libigl 2.6.3 | **6.88** | 4.67 cad-kernel 0.42.1 | 73.9 libigl 2.6.3 |
| C10/coincident-wall | 0.000 | 0.074 anvil-brep 0.2.0 | 0.68 Manifold 4.0.0 | 2.84 | 4.69 arris 0.15.0 | 77.1 libigl 2.6.3 | **10.7** | 7.83 anvil-brep 0.2.0 | 76.3 libigl 2.6.3 |
| C10/same-hole-again | 0.000 | 0.061 cad-kernel 0.42.1 | 0.14 Manifold 4.0.0 | 0.51 | 0.53 OpenCASCADE 8.0.1 | 56.7 libigl 2.6.3 | **12.0** | 5.28 anvil-brep 0.2.0 | 56.3 libigl 2.6.3 |
| C13/slab-box | 0.15 | 1.97 brepkit 4.12.12 |  | 14.5 | 33.6 OpenCASCADE 8.0.1 |  | **97.8** | 58.2 OpenCASCADE 8.0.1 |  |
| C13/slab-slab | 0.33 | 10.8 OpenCASCADE 8.0.1 |  | 32.8 | 51.3 OpenCASCADE 8.0.1 |  | **160** | 74.1 OpenCASCADE 8.0.1 |  |
| C13/slab+slab | 0.47 | 10.8 OpenCASCADE 8.0.1 |  | **51.1** | 52.6 OpenCASCADE 8.0.1 |  | **233** | 89.3 OpenCASCADE 8.0.1 |  |
| C13/slab*slab | 0.31 | 10.8 OpenCASCADE 8.0.1 |  | 28.9 | 50.6 OpenCASCADE 8.0.1 |  | **114** | 59.0 OpenCASCADE 8.0.1 |  |
| C14/gap/1e-9 | 0.078 | 0.000 monstertruck 0.4.3 | 0.000 CGAL 6.2.1 corefinement | **6.96** | 2.23 OpenCASCADE 8.0.1 | 1.16 libigl 2.6.3 | **20.5** | 9.60 anvil-brep 0.2.0 | 1.03 libigl 2.6.3 |
| C14/overlap/1e-9 | 0.078 | 0.004 monstertruck 0.4.3 | 0.000 CGAL 6.2.1 corefinement | **6.96** | 2.23 OpenCASCADE 8.0.1 | 1.81 libigl 2.6.3 | **20.5** | 9.61 anvil-brep 0.2.0 | 1.45 libigl 2.6.3 |
| C14/step/1e-9 | 0.094 | 0.016 anvil-brep 0.2.0 | 0.000 CGAL 6.2.1 corefinement | **6.42** | 9.74 anvil-brep 0.2.0 | 2.01 libigl 2.6.3 | **9.97** | 9.55 anvil-brep 0.2.0 | 1.79 libigl 2.6.3 |
| C14/gap/1e-7 | 0.078 | 0.000 monstertruck 0.4.3 | 0.000 CGAL 6.2.1 corefinement | **6.96** | 2.21 OpenCASCADE 8.0.1 | 1.18 libigl 2.6.3 | **20.5** | 9.60 anvil-brep 0.2.0 | 1.02 libigl 2.6.3 |
| C14/overlap/1e-7 | 0.078 | 0.000 monstertruck 0.4.3 | 0.000 CGAL 6.2.1 corefinement | **6.96** | 2.19 OpenCASCADE 8.0.1 | 1.84 libigl 2.6.3 | **20.5** | 9.55 anvil-brep 0.2.0 | 1.45 libigl 2.6.3 |
| C14/step/1e-7 | 0.10 | 0.016 anvil-brep 0.2.0 | 0.000 CGAL 6.2.1 corefinement | **9.04** | 9.70 anvil-brep 0.2.0 | 2.22 libigl 2.6.3 | **14.2** | 9.62 anvil-brep 0.2.0 | 1.98 libigl 2.6.3 |
| C14/gap/1e-5 | 0.078 | 0.000 monstertruck 0.4.3 | 0.000 CGAL 6.2.1 corefinement | **6.17** | 0.78 OpenCASCADE 8.0.1 | 1.16 libigl 2.6.3 | **21.3** | 9.90 truck (32d7780) | 1.01 libigl 2.6.3 |
| C14/overlap/1e-5 | 0.090 | 0.000 vcad-kernel 0.10.0 | 0.000 CGAL 6.2.1 corefinement | **10.2** | 7.85 arris 0.15.0 | 1.85 libigl 2.6.3 | **20.8** | 9.60 anvil-brep 0.2.0 | 1.46 libigl 2.6.3 |
| C14/step/1e-5 | 0.16 | 0.025 vcad-kernel 0.10.0 | 0.000 CGAL 6.2.1 corefinement | **8.89** | 13.4 arris 0.15.0 | 2.23 libigl 2.6.3 | **14.3** | 13.2 vcad-kernel 0.10.0 | 1.97 libigl 2.6.3 |
| C14/gap/1e-3 | 0.012 | 0.004 monstertruck 0.4.3 | 0.000 CGAL 6.2.1 corefinement | **6.17** | 0.67 OpenCASCADE 8.0.1 | 1.20 libigl 2.6.3 | **21.3** | 9.44 anvil-brep 0.2.0 | 1.01 libigl 2.6.3 |
| C14/overlap/1e-3 | 0.086 | 0.004 monstertruck 0.4.3 | 0.000 CGAL 6.2.1 corefinement | **10.2** | 7.85 arris 0.15.0 | 1.79 libigl 2.6.3 | **20.8** | 9.63 anvil-brep 0.2.0 | 1.48 libigl 2.6.3 |
| C14/step/1e-3 | 0.094 | 0.012 anvil-brep 0.2.0 | 0.000 CGAL 6.2.1 corefinement | **8.89** | 10.1 anvil-brep 0.2.0 | 2.31 libigl 2.6.3 | **14.3** | 9.89 anvil-brep 0.2.0 | 2.17 libigl 2.6.3 |
| C15/plate32 | 15.1 | 62.1 brepkit 4.12.12 |  | **3,884** | 11.0 OpenCASCADE 8.0.1 |  | 3,885 | 8,028 brepkit 4.12.12 |  |
| C15/ball | **1.16** | 1.02 anvil-brep 0.2.0 |  | **203** | 0.045 OpenCASCADE 8.0.1 |  | **203** | 152 anvil-brep 0.2.0 |  |
| C15/ring | **1.20** | 1.31 arris 0.15.0 |  | **292** | 0.032 OpenCASCADE 8.0.1 |  | **292** | 257 arris 0.15.0 |  |
| C15/slab | 2.12 | 9.72 brepkit 4.12.12 |  | **221** | 0.16 OpenCASCADE 8.0.1 |  | 221 | 410 OpenCASCADE 8.0.1 |  |
| C16/mass/plate32 | 0.004 | 0.008 OpenCASCADE 8.0.1 | 0.012 Manifold 4.0.0 | 0.21 | 0.000 OpenCASCADE 8.0.1 | 0.010 Manifold 4.0.0 | 2.20 | 4,144 brepkit 4.12.12 |  |
| C16/points/plate10 | **3.77** | 0.094 OpenCASCADE 8.0.1 | 6.68 Manifold 4.0.0 | 0.21 | 0.12 remus 2026.2.2 | 0.058 Manifold 4.0.0 | **1.80** | 0.000 next.BREP 0.40.0 | 1.55 Manifold 4.0.0 |
| C16/rays/plate10 | **15.2** | 0.000 OpenCASCADE 8.0.1 | 3.24 Manifold 4.0.0 | 0.19 | 0.15 brepkit 4.12.12 | 0.000 Manifold 4.0.0 | **2.66** | 352 brepkit 4.12.12 | 1.28 Manifold 4.0.0 |
| C16/points/ring | **3.90** | 0.041 OpenCASCADE 8.0.1 | 4.69 Manifold 4.0.0 | 0.22 | 0.000 OpenCASCADE 8.0.1 | 0.038 Manifold 4.0.0 | 0.66 | 2.84 OpenCASCADE 8.0.1 | 0.67 Manifold 4.0.0 |
| C16/rays/ring | **10.1** |  | 3.12 Manifold 4.0.0 | 0.77 |  | 0.000 Manifold 4.0.0 | 1.62 |  | 3.34 Manifold 4.0.0 |
| C17/export | 3.70 | 24.9 OpenCASCADE 8.0.1 |  | 0.21 | 0.000 OpenCASCADE 8.0.1 |  |  |  |  |
| C17/import | 4.97 | 16.8 brepkit 4.12.12 |  | **3,572** | 1,475 brepkit 4.12.12 |  | 3,576 | 6,218 brepkit 4.12.12 |  |
| C19/boxes | 0.11 | 0.20 springrep 2.6.1 | 0.000 Manifold 4.0.0 | 0.21 | 0.091 brepkit 4.12.12 | 0.009 Manifold 4.0.0 | 0.20 | 0.022 OpenCASCADE 8.0.1 | 0.017 Manifold 4.0.0 |
| C19/boxes/again | 0.000 | 0.000 brepkit 4.12.12 | 0.000 Manifold 4.0.0 | 0.21 | 0.092 brepkit 4.12.12 | 0.011 Manifold 4.0.0 | 0.20 | 0.031 OpenCASCADE 8.0.1 | 0.011 Manifold 4.0.0 |
| C19/rods | 0.18 | 0.25 OpenCASCADE 8.0.1 | 0.000 Manifold 4.0.0 | 0.21 | 0.075 OpenCASCADE 8.0.1 | 0.008 Manifold 4.0.0 | 0.20 | 0.040 OpenCASCADE 8.0.1 | 0.009 Manifold 4.0.0 |
| C19/rods/again | 0.000 | 0.000 OpenCASCADE 8.0.1 | 0.004 Manifold 4.0.0 | 0.21 | 0.054 OpenCASCADE 8.0.1 | 0.008 Manifold 4.0.0 | 0.20 | 0.028 OpenCASCADE 8.0.1 | 0.000 Manifold 4.0.0 |
| C19/rings | 0.11 | 0.18 OpenCASCADE 8.0.1 |  | 0.21 | 0.064 OpenCASCADE 8.0.1 |  | 0.20 | 0.015 OpenCASCADE 8.0.1 |  |
| C19/rings/again | 0.000 | 0.037 OpenCASCADE 8.0.1 |  | 0.21 | 0.078 OpenCASCADE 8.0.1 |  | 0.20 | 0.039 OpenCASCADE 8.0.1 |  |
| C19/cone-ring | 0.15 | 0.18 OpenCASCADE 8.0.1 | 0.20 Manifold 4.0.0 | 0.21 | 0.053 OpenCASCADE 8.0.1 | 0.000 Manifold 4.0.0 | 0.20 | 0.015 OpenCASCADE 8.0.1 | 0.17 Manifold 4.0.0 |
| C19/cone-ring/again | 0.000 | 0.000 OpenCASCADE 8.0.1 | 0.20 Manifold 4.0.0 | 0.21 | 0.051 OpenCASCADE 8.0.1 | 0.000 Manifold 4.0.0 | 0.20 | 0.002 OpenCASCADE 8.0.1 |  |
| C19/slab-ball | 0.27 | 1.50 OpenCASCADE 8.0.1 |  | 0.20 | 0.27 OpenCASCADE 8.0.1 |  | 0.39 | 0.060 OpenCASCADE 8.0.1 |  |
| C19/slab-ball/again | 0.000 | 0.98 OpenCASCADE 8.0.1 |  | 0.20 | 0.27 OpenCASCADE 8.0.1 |  | 0.41 | 0.12 OpenCASCADE 8.0.1 |  |
| C19/slab-ring | 0.16 | 1.24 OpenCASCADE 8.0.1 |  | 0.21 | 0.19 OpenCASCADE 8.0.1 |  | 0.35 | 0.12 OpenCASCADE 8.0.1 |  |
| C19/slab-ring/again | 0.004 | 0.77 OpenCASCADE 8.0.1 |  | 0.21 | 0.25 OpenCASCADE 8.0.1 |  | 0.35 | 0.19 OpenCASCADE 8.0.1 |  |
| C19/slab-slab | 0.51 | 1.71 OpenCASCADE 8.0.1 |  | 0.22 | 0.70 OpenCASCADE 8.0.1 |  | 0.82 | 0.38 OpenCASCADE 8.0.1 |  |
| C19/slab-slab/again | 0.020 | 1.13 OpenCASCADE 8.0.1 |  | 0.23 | 0.67 OpenCASCADE 8.0.1 |  | 0.96 | 0.56 OpenCASCADE 8.0.1 |  |
| C19/plate10-pin | 0.041 | 0.061 OpenCASCADE 8.0.1 | 2.79 Manifold 4.0.0 | 0.44 | 0.002 OpenCASCADE 8.0.1 | 0.045 Manifold 4.0.0 | 1.63 | 2.75 OpenCASCADE 8.0.1 |  |
| C19/plate10-pin/again | 0.000 | 0.082 OpenCASCADE 8.0.1 | 2.79 Manifold 4.0.0 | 0.34 | 0.002 OpenCASCADE 8.0.1 | 0.89 Manifold 4.0.0 | 1.70 | 2.90 OpenCASCADE 8.0.1 |  |
| C19/plate10-plate10 | 0.041 | 0.26 OpenCASCADE 8.0.1 |  | 0.25 | 0.13 brepkit 4.12.12 |  | **1.71** | 0.53 springrep 2.6.1 |  |
| C19/plate10-plate10/again | 0.000 | 0.15 OpenCASCADE 8.0.1 |  | 0.25 | 0.13 brepkit 4.12.12 |  | 1.61 | 5.08 OpenCASCADE 8.0.1 |  |
| C20/assembly1000 | **1.61** | 0.41 OpenCASCADE 8.0.1 |  | **14.2** | 0.000 OpenCASCADE 8.0.1 |  | 1.25 | 7.80 OpenCASCADE 8.0.1 |  |
| C21/block-hole | 0.18 | 0.053 springrep 2.6.1 |  | 0.45 | 1.45 next.BREP 0.40.0 |  | 0.45 | 0.63 springrep 2.6.1 |  |
| C21/torus | 0.18 | 16.1 next.BREP 0.40.0 |  | 0.28 | 1.21 next.BREP 0.40.0 |  | 0.28 | 0.64 next.BREP 0.40.0 |  |
| C21/plate32 | 1.79 | 195 next.BREP 0.40.0 |  | 0.51 | 22.8 next.BREP 0.40.0 |  |  |  |  |
| C21/plate32-across | 0.52 | 67.6 next.BREP 0.40.0 |  | 0.43 | 0.97 next.BREP 0.40.0 |  |  |  |  |
| C21/menger2 | 0.38 | 9.85 next.BREP 0.40.0 |  | 0.57 | 28.0 next.BREP 0.40.0 |  | 1.12 | 1.91 next.BREP 0.40.0 |  |
| C22/block-hole | 0.15 | 0.17 springrep 2.6.1 | 0.52 Manifold 4.0.0 | **20.1** | 16.3 arris 0.15.0 | 227 Manifold 4.0.0 | **26.1** | 31.1 brepkit 4.12.12 | 227 Manifold 4.0.0 |
| C22/torus | 0.23 | 1.33 springrep 2.6.1 | 11.6 Manifold 4.0.0 | **34.4** | 41.0 OpenCASCADE 8.0.1 | 7,276 Manifold 4.0.0 | **34.4** | 41.5 OpenCASCADE 8.0.1 | 7,273 Manifold 4.0.0 |
| C22/plate32 | 4.06 | 26.5 brepkit 4.12.12 | 365 Manifold 4.0.0 | **2,578** | 3,324 brepkit 4.12.12 | 224,180 Manifold 4.0.0 | **5,081** | 5,816 brepkit 4.12.12 |  |
| C22/plate32-across | 1.02 | 14.1 OpenCASCADE 8.0.1 | 176 Manifold 4.0.0 | **554** | 697 OpenCASCADE 8.0.1 | 112,719 Manifold 4.0.0 | 2,125 | 6,673 brepkit 4.12.12 |  |
| C22/menger2 | **0.73** | 1.71 arris 0.15.0 | 0.67 Manifold 4.0.0 | **493** | 367 OpenCASCADE 8.0.1 | 370 Manifold 4.0.0 | **933** | 1,354 OpenCASCADE 8.0.1 | 374 Manifold 4.0.0 |
| C22/slab | 0.20 | 1.10 brepkit 4.12.12 |  | **44.9** | 49.7 OpenCASCADE 8.0.1 |  | **123** | 65.5 OpenCASCADE 8.0.1 |  |
| C23/H50/build | 0.33 | 1.90 OpenCASCADE 8.0.1 | 12.6 Manifold 4.0.0 | **146** | 188 OpenCASCADE 8.0.1 | 4,186 Manifold 4.0.0 | **184** | 221 cad-kernel 0.42.1 | 4,182 Manifold 4.0.0 |
| C23/H50/change | 0.29 | 1.42 OpenCASCADE 8.0.1 | 12.4 Manifold 4.0.0 | **136** | 175 OpenCASCADE 8.0.1 | 4,187 Manifold 4.0.0 | **184** | 222 cad-kernel 0.42.1 | 4,181 Manifold 4.0.0 |
| C23/H100/build | 0.63 | 3.12 OpenCASCADE 8.0.1 | 25.8 Manifold 4.0.0 | **292** | 383 cad-kernel 0.42.1 | 8,261 Manifold 4.0.0 | **361** | 380 cad-kernel 0.42.1 |  |
| C23/H100/change | 0.61 | 2.63 OpenCASCADE 8.0.1 | 23.8 Manifold 4.0.0 | **282** | 370 OpenCASCADE 8.0.1 | 8,261 Manifold 4.0.0 | **361** | 378 cad-kernel 0.42.1 | 8,253 Manifold 4.0.0 |
| C23/H200/build | 1.36 | 5.61 OpenCASCADE 8.0.1 | 52.4 Manifold 4.0.0 | **581** | 771 OpenCASCADE 8.0.1 | 16,518 Manifold 4.0.0 |  |  |  |
| C23/H200/change | 1.21 | 5.14 OpenCASCADE 8.0.1 | 51.2 Manifold 4.0.0 | **572** | 758 OpenCASCADE 8.0.1 | 16,516 Manifold 4.0.0 |  |  |  |
| C24/place | 0.24 | 0.020 OpenCASCADE 8.0.1 | 0.25 Manifold 4.0.0 | **131** | 118 OpenCASCADE 8.0.1 | 343 Manifold 4.0.0 | **168** | 184 OpenCASCADE 8.0.1 | 2,036 Manifold 4.0.0 |
| C24/mass | 0.008 | 0.000 OpenCASCADE 8.0.1 | 1,325 Manifold 4.0.0 | 0.21 | 0.025 OpenCASCADE 8.0.1 | 0.000 Manifold 4.0.0 | **1.03** | 1.07 OpenCASCADE 8.0.1 | 0.89 Manifold 4.0.0 |
| C25/field-box | 0.14 | 1.58 brepkit 4.12.12 |  | 16.0 | 43.8 OpenCASCADE 8.0.1 |  | **117** | 51.8 next.BREP 0.40.0 |  |
| C25/field-field | 0.13 | 7.63 next.BREP 0.40.0 |  | 39.8 | 62.9 OpenCASCADE 8.0.1 |  | **229** | 120 OpenCASCADE 8.0.1 |  |
| C25/field+field | 0.13 | 7.38 springrep 2.6.1 |  | **54.2** | 61.9 OpenCASCADE 8.0.1 |  | **253** | 152 next.BREP 0.40.0 |  |
| C26/grid3 | **0.70** | 1.03 springrep 2.6.1 | 0.098 geogram 1.10.2 | 12.7 | 34.0 springrep 2.6.1 | 27.6 Manifold 4.0.0 | 11.7 | 31.4 springrep 2.6.1 | 25.4 Manifold 4.0.0 |
| C26/grid6 | 1.72 | 8.24 springrep 2.6.1 | 2.72 Manifold 4.0.0 | 10.8 | 38.5 springrep 2.6.1 | 127 Manifold 4.0.0 | 10.4 | 26.5 springrep 2.6.1 | 126 Manifold 4.0.0 |
| C26/wall6 | **0.82** | 2.26 SMLib (smlib-rs) | 0.61 Manifold 4.0.0 | 36.7 | 116 brepkit 4.12.12 | 76.7 Manifold 4.0.0 | **50.5** | 119 cad-kernel 0.42.1 | 74.3 Manifold 4.0.0 |
| C26/wall20 | 2.58 | 54.1 next.BREP 0.40.0 | 5.45 Manifold 4.0.0 | 122 | 544 next.BREP 0.40.0 | 787 Manifold 4.0.0 | 162 | 3,275 OpenCASCADE 8.0.1 | 773 Manifold 4.0.0 |
| C27/read/bracket-5 | **0.80** | 0.78 arris 0.15.0 |  | **20.5** | 13.7 brepkit 4.12.12 |  | **20.4** | 10.5 brepkit 4.12.12 |  |
| C27/cut/bracket-5 | 0.012 | 0.22 cad-kernel 0.42.1 |  | **4.79** | 4.36 arris 0.15.0 |  | **24.9** | 18.5 brepkit 4.12.12 |  |
| C27/read/bracket-6 | **0.73** | 0.62 cad-kernel 0.42.1 |  | **23.2** | 0.000 SolidCraft 0.69.1 (solidcore) |  | **23.1** | 10.5 brepkit 4.12.12 |  |
| C27/cut/bracket-6 | 0.012 | 0.18 cad-kernel 0.42.1 |  | **4.79** | 4.50 arris 0.15.0 |  | **26.4** | 18.5 brepkit 4.12.12 |  |
| C27/read/wavy-5 | **1.43** | 1.83 brepkit 4.12.12 |  | **108** | 63.7 brepkit 4.12.12 |  | **106** | 63.4 brepkit 4.12.12 |  |
| C27/cut/wavy-5 | **0.18** | 0.26 cad-kernel 0.42.1 |  | **12.4** | 16.0 OpenCASCADE 8.0.1 |  | **138** | 100 OpenCASCADE 8.0.1 |  |
| C27/read/wavy-6 | **1.54** | 1.71 brepkit 4.12.12 |  | **108** | 63.7 brepkit 4.12.12 |  | **106** | 63.4 brepkit 4.12.12 |  |
| C27/cut/wavy-6 | **0.28** | 0.16 cad-kernel 0.42.1 |  | **12.5** | 15.9 OpenCASCADE 8.0.1 |  | **138** | 100 OpenCASCADE 8.0.1 |  |
| C28/crossing | 0.52 | 3.24 OpenCASCADE 8.0.1 |  | 2.69 | 7.58 OpenCASCADE 8.0.1 |  | 2.05 | 7.38 OpenCASCADE 8.0.1 |  |
| C28/roof | 0.52 | 3.22 OpenCASCADE 8.0.1 |  | 2.37 | 11.3 OpenCASCADE 8.0.1 |  | 2.01 | 11.1 OpenCASCADE 8.0.1 |  |

**Cases in which Heartwood does not need at most two thirds of the best rival:**

- **Peak, against all**: 21 of 112 cases need more than two thirds of the best: C9/L1/multi, C9/L2/seq, C9/L2/multi, C9/L3/seq, C9/L3/multi, C15/ball, C15/ring, C16/points/plate10, C16/rays/plate10, C16/points/ring, C16/rays/ring, C20/assembly1000, C22/menger2, C26/grid3, C26/wall6, C27/read/bracket-5, C27/read/bracket-6, C27/read/wavy-5, C27/cut/wavy-5, C27/read/wavy-6, C27/cut/wavy-6.

- **Peak, against exact kernels only**: 15 of 110 cases need more than two thirds of the best: C9/L1/multi, C9/L2/seq, C15/ball, C15/ring, C16/points/plate10, C16/rays/plate10, C16/points/ring, C20/assembly1000, C26/grid3, C27/read/bracket-5, C27/read/bracket-6, C27/read/wavy-5, C27/cut/wavy-5, C27/read/wavy-6, C27/cut/wavy-6.

- **What a result adds beside its operands, against all**: 67 of 112 cases need more than two thirds of the best: C1, C2, C3, C4/N4/seq, C4/N4/multi, C4/N10/seq, C4/N10/multi, C4/N32/multi, C6/common, C6/fuse, C7, C8/sphere-box, C8/sphere+sphere, C8/cone-cylinder, C8/torus-box, C8/torus*cylinder, C9/L1/seq, C9/L1/multi, C9/L2/seq, C9/L2/multi, C9/L3/seq, C9/L3/multi, C10/tangent-hole, C10/tangent-boss, C10/cyl+cyl-tangent, C10/cyl-cyl-inner-tangent, C13/slab+slab, C14/gap/1e-9, C14/overlap/1e-9, C14/step/1e-9, C14/gap/1e-7, C14/overlap/1e-7, C14/step/1e-7, C14/gap/1e-5, C14/overlap/1e-5, C14/step/1e-5, C14/gap/1e-3, C14/overlap/1e-3, C14/step/1e-3, C15/plate32, C15/ball, C15/ring, C15/slab, C17/import, C20/assembly1000, C22/block-hole, C22/torus, C22/plate32, C22/plate32-across, C22/menger2, C22/slab, C23/H50/build, C23/H50/change, C23/H100/build, C23/H100/change, C23/H200/build, C23/H200/change, C24/place, C25/field+field, C27/read/bracket-5, C27/cut/bracket-5, C27/read/bracket-6, C27/cut/bracket-6, C27/read/wavy-5, C27/cut/wavy-5, C27/read/wavy-6, C27/cut/wavy-6.

- **What a result adds beside its operands, against exact kernels only**: 63 of 110 cases need more than two thirds of the best: C1, C2, C3, C4/N4/seq, C4/N4/multi, C4/N10/seq, C4/N10/multi, C4/N32/multi, C6/common, C6/fuse, C7, C8/sphere-box, C8/sphere+sphere, C8/cone-cylinder, C8/torus-box, C8/torus*cylinder, C9/L1/seq, C9/L1/multi, C9/L2/seq, C9/L2/multi, C10/tangent-hole, C10/tangent-boss, C10/cyl+cyl-tangent, C10/cyl-cyl-inner-tangent, C13/slab+slab, C14/gap/1e-9, C14/overlap/1e-9, C14/gap/1e-7, C14/overlap/1e-7, C14/step/1e-7, C14/gap/1e-5, C14/overlap/1e-5, C14/gap/1e-3, C14/overlap/1e-3, C14/step/1e-3, C15/plate32, C15/ball, C15/ring, C15/slab, C17/import, C20/assembly1000, C22/block-hole, C22/torus, C22/plate32, C22/plate32-across, C22/menger2, C22/slab, C23/H50/build, C23/H50/change, C23/H100/build, C23/H100/change, C23/H200/build, C23/H200/change, C24/place, C25/field+field, C27/read/bracket-5, C27/cut/bracket-5, C27/read/bracket-6, C27/cut/bracket-6, C27/read/wavy-5, C27/cut/wavy-5, C27/read/wavy-6, C27/cut/wavy-6.

- **What a result takes on its own, against all**: 69 of 106 cases need more than two thirds of the best: C1, C2, C3, C4/N4/seq, C4/N4/multi, C4/N10/seq, C6/common, C6/fuse, C7, C8/sphere-box, C8/sphere+sphere, C8/torus-box, C8/torus*cylinder, C9/L1/seq, C9/L1/multi, C9/L2/seq, C9/L2/multi, C9/L3/seq, C9/L3/multi, C10/tangent-hole, C10/tangent-boss, C10/cyl+cyl-tangent, C10/cyl-cyl-inner-tangent, C10/coincident-wall, C10/same-hole-again, C13/slab-box, C13/slab-slab, C13/slab+slab, C13/slab*slab, C14/gap/1e-9, C14/overlap/1e-9, C14/step/1e-9, C14/gap/1e-7, C14/overlap/1e-7, C14/step/1e-7, C14/gap/1e-5, C14/overlap/1e-5, C14/step/1e-5, C14/gap/1e-3, C14/overlap/1e-3, C14/step/1e-3, C15/ball, C15/ring, C16/points/plate10, C16/rays/plate10, C19/plate10-plate10, C22/block-hole, C22/torus, C22/plate32, C22/menger2, C22/slab, C23/H50/build, C23/H50/change, C23/H100/build, C23/H100/change, C24/place, C24/mass, C25/field-box, C25/field-field, C25/field+field, C26/wall6, C27/read/bracket-5, C27/cut/bracket-5, C27/read/bracket-6, C27/cut/bracket-6, C27/read/wavy-5, C27/cut/wavy-5, C27/read/wavy-6, C27/cut/wavy-6.

- **What a result takes on its own, against exact kernels only**: 65 of 103 cases need more than two thirds of the best: C1, C2, C3, C4/N4/seq, C4/N4/multi, C4/N10/seq, C6/common, C6/fuse, C7, C8/sphere-box, C8/sphere+sphere, C8/torus-box, C8/torus*cylinder, C9/L1/seq, C9/L1/multi, C9/L2/seq, C9/L2/multi, C10/tangent-hole, C10/tangent-boss, C10/cyl+cyl-tangent, C10/cyl-cyl-inner-tangent, C10/coincident-wall, C10/same-hole-again, C13/slab-box, C13/slab-slab, C13/slab+slab, C13/slab*slab, C14/gap/1e-9, C14/overlap/1e-9, C14/step/1e-9, C14/gap/1e-7, C14/overlap/1e-7, C14/step/1e-7, C14/gap/1e-5, C14/overlap/1e-5, C14/step/1e-5, C14/gap/1e-3, C14/overlap/1e-3, C14/step/1e-3, C15/ball, C15/ring, C16/points/plate10, C19/plate10-plate10, C22/block-hole, C22/torus, C22/plate32, C22/menger2, C22/slab, C23/H50/build, C23/H50/change, C23/H100/build, C23/H100/change, C24/place, C24/mass, C25/field-box, C25/field-field, C25/field+field, C27/read/bracket-5, C27/cut/bracket-5, C27/read/bracket-6, C27/cut/bracket-6, C27/read/wavy-5, C27/cut/wavy-5, C27/read/wavy-6, C27/cut/wavy-6.

**What the bytes of a small result are.** A block with a hole (C1) takes 9.8 kB on its own. The layouts of its 6 loops on cut faces are 2.6 kB, the curves of its 14 edges 2.8 kB, its 7 faces 2.2 kB, and the tables and the body 1.6 kB. The four parts have one cause in common: every record has the size of its largest kind. A line needs 64 bytes with its ends, and its record has 200, because it has room for an ellipse and carries a box. A plane needs 72 bytes, and a face has 320 with room for a torus, a box, two loops and some notes. anvil-brep needs 5.3 kB for the same solid. To come to two thirds of that, Heartwood would have to store a third of what it does now. The repairs in this note took 14% off, and the rest needs other records, not less waste. In the plate with 1024 holes, half of all bytes are layouts.

## What is necessary, and what the code does

Five cases, worked out by hand. A **layout** is a loop written in the parameters of its surface. A **location** asks whether a point is in a face. A **column** is a line of constant first parameter with all its hits on the boundary, which is how loops are sorted into regions.

| Case | Step | Necessary | Before | Now |
|---|---|---:|---:|---:|
| C1 | Pairs of surfaces intersected | 2 | 2 | 2 |
| C1 | Edges put against a surface | 0 | 0 | 0 |
| C1 | Locations | 4 | 4 | 4 |
| C1 | Layouts | 8 | 12 | 12 |
| C1 | Columns | 3 | 12 | 12 |
| C1 | Points of curves | about 50 | 186 | 126 |
| C4/N4/multi | Pairs of surfaces intersected | 32 | 32 | 32 |
| C4/N4/multi | Edges put against a surface | 0 | 0 | 0 |
| C4/N4/multi | Locations | 64 | 64 | 64 |
| C4/N4/multi | Layouts | 98 | 162 | 162 |
| C4/N4/multi | Columns | 48 | 98 | 98 |
| C4/N4/multi | Points of curves | about 700 | 2,466 | 1,746 |
| C5 | Pairs of surfaces intersected | 2 | 2 | 2 |
| C5 | Edges put against a surface | 0 | 0 | 0 |
| C5 | Locations | 4 | 4 | 4 |
| C5 | Layouts | 6 | 10 | 10 |
| C5 | Columns | 3 | 12 | 12 |
| C5 | Points of curves | about 45 | 2,202 | 110 |
| C14/gap/1e-9 | Pairs of surfaces intersected | 5 | 18 | 18 |
| C14/gap/1e-9 | Edges put against a surface | 4 | 23 | 23 |
| C14/gap/1e-9 | Locations | 8 | 26 | 26 |
| C14/gap/1e-9 | Layouts | 3 | 13 | 13 |
| C14/gap/1e-9 | Columns | 1 | 3 | 3 |
| C14/gap/1e-9 | Points of curves | about 40 | 399 | 295 |
| C2 | Pairs of surfaces intersected | 6 | 6 | 6 |
| C2 | Edges put against a surface | 6 | 6 | 6 |
| C2 | Locations | 18 | 18 | 18 |
| C2 | Layouts | 12 | 21 | 18 |
| C2 | Columns | 6 | 12 | 12 |
| C2 | Points of curves | about 140 | 636 | 420 |

**C1, a hole through a block.** Two pairs of surfaces meet, the wall with the top and with the bottom. The result has 2 circles and no point. A circle that meets no edge is in both faces or in neither, so one location in each of two faces proves it, 4 in all. Each circle needs a box (8 points at most) and 2 layouts (4 or 5 points each), and 4 loops of the operands need a layout as well. The code does these numbers of pairs and locations exactly.

- *Layouts, 12 where 8 are necessary.* The other 4 belong to the discs that the hole takes out of the block and to the two ends of the tool. They are needed to know that they are regions of their own. They come from the same points as the layouts on the other side of the cut. See the end of this note for what sharing them would gain.
- *Columns, 12 where 3 are necessary.* One column through the wall meets all of its rings and shows their order. Each ring asks for a column of its own. The reason is that loops of a flat face lie anywhere, and the code treats both alike. See the end of this note.

**C4/N4/multi, 16 holes at once.** 32 pairs, 32 circles and 64 locations are necessary, and the code does as many. For 1024 holes one step was quadratic: for each new ring, every ring so far was asked whether it runs along the same path. That was a sixth of all instructions of C4/N32/multi.

**C5, one more hole in a plate with 1024.** The same 2 pairs, 2 circles and 4 locations as in C1. The two flat faces have 1025 loops each, and a face is an array of loops, so 2050 loops have to be copied. Everything else should not depend on the 1024 holes. Yet each loop was looked at in about ten passes: for a point on it that was thrown away, for a column that cannot reach it, for a search in a sorted list, for its box, and through a lock around its layout. Evaluations fell from 2202 to 110. What is left per loop is copying it, its place in the layout of the face, and one comparison with the box of the new hole.

**C14/gap/1e-9, a block on another one, both turned.** One pair of faces lies on the same plane, and the four walls of the upper block meet the plane of that contact, so 5 pairs matter. The boxes of faces are along the axes. In a turned part they overlap where the faces do not, so 18 pairs are intersected. To test the corners of the faces first brings that to 5, and we built it, but it costs as much as it saves: two planes are intersected in a few steps, and the rest of the work for a pair stays. 13 loops are laid out where 3 are necessary, for the same reason.

**C2, two blocks that share a corner.** 6 pairs of faces cross, in 6 segments with 6 points where an edge of one block enters the other, each with 1 location. The code intersects 6 pairs and puts 6 edges against faces. It asks 18 locations: 6 for the points, and 12 that prove for each segment that its middle is in both faces. The first 6 do not settle the other 12, as a face can have several loops between two points. The 18 layouts are 6 of the operands and 12 of the parts that the cut makes, and half of these are thrown away.

C20 has no boolean in it. Its box tree hands 864 pairs of its 1000 solids to the exact test, and all 864 are close, so no pair is asked in vain. The rest goes into quick tables for 2908 faces, each of which is asked about 1.8 times on average.

## What was changed

Each line is a commit of its own. After every one the digest printed the same lines, and the tests of the crate passed but for the one named at the end, which failed at the start as well. The digest of the last one is also the same with one thread and with four. Numbers are against the version before that commit.

- **Look only at the loops near a new hole.** `split_face` worked out a point on every old loop and then threw it away if the loop was far from the cut. C1: -0.3% instructions; C5: -17.3% instructions.
- **Stay on the calling thread when there is only one.** `par::join` handed work to the pool even when it has one thread. The count for large cases goes up, because callgrind did not see that work before. C1: -0.0% instructions; C4/N32/multi: +1.9% instructions; C5: -0.5% instructions.
- **Work out the end of a piece of boundary once.** `chart::build` evaluated the curve twice at each end, once to look for a pole and once for the coordinates. C1: -6.0% instructions; C4/N32/multi: -4.4% instructions; C6/fuse: -2.8% instructions.
- **Copy the layout of a hole without a cell to fill.** A loop kept its layout in a cell that can be filled later, and to copy such a cell goes through a lock. A layout that is known is now copied as a pointer. C1: -0.0% instructions; C4/N10/seq: -3.6% instructions; C5: -9.5% instructions.
- **Go through the old loops of a face a run at a time.** `Sew::build` looked up the fragment, the face and a hash entry for each old loop, and searched a sorted list for each. C1: +0.2% instructions; C4/N10/seq: -8.8% instructions, -5.9% allocations, -0.1% peak; C5: -22.7% instructions, -12.2% allocations, -3.9% peak.
- **Stop at the first loop that leaves the other solid.** The label step put a box around all loops of a fragment, only to ask whether all of them are inside another box. C1: -0.2% instructions; C4/N10/seq: -2.2% instructions; C5: -6.4% instructions.
- **Pass over the loops that a column of a flat face does not reach.** A loop knows the range of columns that can meet it, so two comparisons take the place of one for each of its pieces. C1: +2.0% instructions, +1.2% peak, +1.3% kept; C4/N10/seq: -4.4% instructions, +1.8% peak, +1.9% kept; C5: -17.5% instructions, +0.1% peak, +0.1% kept.
- **Find a ring that runs along another without looking at all of them.** The quadratic step of C4. Rings are now kept in the order of their middles along one direction, and only those in reach are compared. C1: +0.5% instructions, +0.3% peak; C4/N32/multi: -14.5% instructions, +0.7% allocations, +0.4% peak.
- **Give a chunk of a table room for what it holds.** Tables have chunks of 32 places, and a block with 6 faces kept room for 32. A chunk now has room for 4, 8, 16 or 32. Files keep their format. C1: +0.4% instructions, -6.1% peak, -10.7% kept; C2: +2.6% instructions, +1.1% allocations, -2.5% peak, -4.7% kept; C5: -0.2% instructions, -0.1% peak, -0.1% kept.
- **Let the loops of a face share its frame.** Each layout had a copy of the frame of its surface, 96 of its 520 bytes, to compare it with that of the face. The loops now share one, and the comparison is mostly one of pointers. C1: -0.8% instructions, +2.9% allocations, -5.0% peak, -5.2% kept; C4/N32/multi: -0.4% instructions, +2.9% allocations, -9.4% peak, -9.7% kept; C5: -26.6% instructions, +0.8% allocations, -0.3% peak, -0.4% kept.
- **Do not lay out the faces that a union only copies.** Faces far from the cut were laid out just to hand the layout on. C2: -2.2% instructions, -3.3% allocations, -5.8% peak, -11.2% kept; C14/gap/1e-9: +1.1% instructions; C26/wall6: +1.1% instructions, -1.7% allocations, -14.2% peak, -30.1% kept.
- **Pass over untouched loops without a search for each.** The list of cut loops is sorted, so both lists can be walked together. The gain is in allocations more than in instructions. C1: +0.2% instructions; C4/N10/seq: -1.9% instructions, -6.2% allocations, -0.1% peak; C5: -2.0% instructions, -13.7% allocations, -4.1% peak.
- **Put the hits of many rays straight into one list.** With one thread, `rays_many` collected blocks of hits and then copied them into one list, so every hit was there twice. C16/rays/plate10: -9.5% allocations, -25.1% peak.
- **Keep the layouts of solids that are gathered into one.** `Body::append` forgot layouts that the tools already had, and took a list from the heap for each loop. C4/N4/multi: -0.6% instructions, -8.4% allocations; C4/N32/multi: -0.8% instructions, -11.2% allocations.
- **Take over the box of a plate that gets another hole.** The new box is the old one and those of the new curves, so the old loops need not be read again. The gain comes with the next cut. C1: +0.7% instructions; C4/N10/seq: -3.6% instructions; C5: +1.5% instructions.

From the start to the end:

| Case | Instructions before | now | | Allocations before | now | Peak bytes before | now | | Kept bytes before | now | | Copied bytes before | now |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| C1 | 167,932 | 162,713 | -3% | 103 | 106 | 13,076 | 11,840 | -9% | 7,552 | 6,480 | -14% | 47,048 | 43,856 |
| C4/N4/seq | 2,913,622 | 2,582,394 | -11% | 1,841 | 1,781 | 67,220 | 62,328 | -7% | 56,832 | 52,840 | -7% | 713,424 | 673,648 |
| C4/N4/multi | 2,458,448 | 2,346,311 | -5% | 734 | 701 | 160,784 | 148,764 | -7% | 34,704 | 31,496 | -9% | 560,976 | 519,320 |
| C4/N32/seq | 1,484,131,317 | 578,412,246 | -61% | 146,354 | 118,694 | 3,568,548 | 3,355,064 | -6% | 3,412,504 | 3,199,416 | -6% | 46,141,592 | 43,903,864 |
| C4/N32/multi | 211,806,083 | 173,096,503 | -18% | 34,509 | 32,460 | 10,242,368 | 9,470,012 | -8% | 1,992,160 | 1,828,976 | -8% | 34,859,562 | 32,332,666 |
| C5 | 2,794,978 | 914,482 | -67% | 148 | 113 | 208,436 | 191,464 | -8% | 89,640 | 89,272 | -0% | 44,424 | 41,736 |
| C14/gap/1e-9 | 402,073 | 415,237 | +3% | 193 | 206 | 30,876 | 30,284 | -2% | 15,872 | 15,160 | -4% | 73,840 | 75,296 |
| C14/overlap/1e-9 | 402,170 | 415,332 | +3% | 193 | 206 | 30,876 | 30,284 | -2% | 15,872 | 15,160 | -4% | 73,840 | 75,296 |
| C14/step/1e-9 | 831,691 | 842,629 | +1% | 294 | 308 | 47,592 | 45,976 | -3% | 16,608 | 16,008 | -4% | 145,368 | 140,280 |
| C14/gap/1e-7 | 410,601 | 423,570 | +3% | 193 | 206 | 30,876 | 30,284 | -2% | 15,872 | 15,160 | -4% | 74,624 | 76,080 |
| C14/overlap/1e-7 | 393,750 | 406,912 | +3% | 193 | 206 | 30,876 | 30,284 | -2% | 15,872 | 15,160 | -4% | 73,840 | 75,296 |
| C14/step/1e-7 | 1,529,644 | 1,548,911 | +1% | 495 | 509 | 50,958 | 49,342 | -3% | 19,128 | 18,368 | -4% | 259,972 | 249,356 |
| C14/gap/1e-5 | 328,222 | 334,798 | +2% | 169 | 182 | 29,578 | 29,146 | -1% | 15,352 | 14,720 | -4% | 67,592 | 69,928 |
| C14/overlap/1e-5 | 525,575 | 531,519 | +1% | 227 | 240 | 40,182 | 38,950 | -3% | 19,552 | 18,520 | -5% | 104,520 | 103,192 |
| C14/step/1e-5 | 838,517 | 849,834 | +1% | 303 | 317 | 50,958 | 49,342 | -3% | 19,128 | 18,368 | -4% | 151,192 | 146,896 |
| C14/gap/1e-3 | 336,126 | 342,702 | +2% | 169 | 182 | 29,578 | 29,146 | -1% | 15,352 | 14,720 | -4% | 67,592 | 69,928 |
| C14/overlap/1e-3 | 531,791 | 537,735 | +1% | 227 | 240 | 40,182 | 38,950 | -3% | 19,552 | 18,520 | -5% | 104,136 | 102,808 |
| C14/step/1e-3 | 839,241 | 850,558 | +1% | 303 | 317 | 50,958 | 49,342 | -3% | 19,128 | 18,368 | -4% | 151,192 | 146,896 |
| C20/assembly1000 | 18,607,308 | 18,784,438 | +1% | 5,871 | 5,871 | 1,404,512 | 1,404,512 | +0% | 976,064 | 976,064 | +0% | 787,786 | 787,786 |
| gears/gear_with_hub | 3,675,584 | 3,630,609 | -1% | 1,048 | 1,106 | - | - | - | - | - | - | 328,372 | 344,508 |
| housings/gearbox | 5,226,306 | 5,250,325 | +0% | 2,393 | 2,474 | - | - | - | - | - | - | 922,994 | 868,018 |
| pipes/flanged_tee | 6,456,793 | 6,305,090 | -2% | 1,820 | 1,820 | - | - | - | - | - | - | 832,348 | 734,972 |

Three attempts were measured and taken out again: a face with a single loop does not have to be sorted into regions, but such faces are rare among those that are cut (0%). Laying out both sides of a cut from the same points, and testing the corners of flat faces before they are intersected, are in the list below.

## What is still possible, by gain

For the size of results, which is where the others are ahead:

1. **Smaller records.** Curves and surfaces as records of the size of their kind, and layouts that keep the three numbers of a corner once instead of twice: a layout has 256 bytes for up to four pieces, and 120 would do. Worked out from the sizes, this takes about 20% off C1 and 15% off C4/N32/multi. It touches `Curve`, `Surface` and `Seg` in `topo/chart.rs`, so it is work for one builder alone.
2. **Boxes that are worked out when asked.** The box of a line follows from its ends. 48 of the 200 bytes of each edge, and the same in each layout. About 10% of both.

For the instructions. The numbers are shares of all instructions of a case, read from the profile. They say what a step costs now, so they are the most that a change there could gain.

1. **An array of loops per face.** A plate with n holes copies n loops for each new hole, and lays out the face by going through all of them. This is nearly all that is left in C4/N32/seq, where a hole costs 565 thousand instructions on average against 163 thousand in a plain block (C1). Loops in chunks that versions share, as faces and edges are, would make the cost of a hole independent of the others: about two thirds of C4/N32/seq and C5, and most of the 89 kB that C5 keeps. `Face::loops` is a public list that every part of the kernel reads, so this is a change for a time when no one else is at work on it.
2. **One column for all rings of a wall.** The wall of a hole asks one column for each of its rings, and a single one meets them all. About 4% of C1, in `Chart::groups`.
3. **Layouts of parts that are thrown away.** Every ring that is cut into a face is laid out for the hole and for the disc, from the same points. Sharing these points between the two gains 1.5% on C1 and 2.1% on C4/N32/multi. We built it and took it out, as it needs a memory between two calls and stays below 3%. To label the parts before they are laid out would gain more, about 6% of C1, but the regions of a face are found with these layouts.
4. **Rays and points in batches.** Of the 13.9 MB of C16/rays/plate10, the kernel takes 9.1 MB for the hits and their list. The other 4.8 MB are a copy of the rays in the adapter `crates/heartwood-bench/src/kernel.rs`, and 2.4 of the 3.8 MB of C16/points are a copy of the points. A call that takes plain arrays of numbers, or that only counts, would need neither.
5. **Boxes of circles.** `Curve::bbox` finds the box of a circle with three arc tangents and up to eight points, and there is a formula with three square roots. About 4% of C1. The last bits of the boxes would change, and with them perhaps the digest, so it needs a decision.
6. **Pairs of flat faces that do not meet.** In turned parts, 18 pairs were intersected in C14/gap where 5 meet. A test of the corners brought that to 5. It gained 0.2% there and cost 4% on the wall of blocks in C26, because two planes are intersected in a few steps. We took it out again. It would pay only where the test also saves the layouts of these faces.
7. **Faces that are laid out and never asked.** Each face in a pair is laid out when the pair is found. In C14/gap 13 loops are laid out and 3 are necessary. Up to 10% there.

## Faults that were there before

The test `random_pairs_that_agree_almost` in `crates/heartwood/tests/near.rs` fails at the start commit as well as now. Pair 165 is the smallest input:

- Block A is (0,0,0) (10,10,10). Block B is (0,2,0) (6,8,6), turned by 1e-6 radians about the axis (-0.0760, 0.4237, -0.9026) through its corner (0,2,0), and then moved by 1e-5 along (-0.5396, 0.6438, -0.5426). So B sticks out of A by up to 8.4e-6.
- A ∪ B gives a volume of 1000.0000000, and B ∪ A gives 1000.0003076.
- Where: `retry` in `crates/heartwood/src/boolean/mod.rs`. At the usual tolerance both orders end with contradictory labels. Then the order B, A succeeds with a tenth of the tolerance and keeps the thin layer. The order A, B fails there too, fails at ten times the tolerance, and succeeds at a hundred times, which is wider than the layer. The layer is lost without a word, and the result passes `check`.

It was not repaired, as this job is not about it.

Two checks of the workspace fail at the start commit as well:

- `the_smaller_cases_are_right` in `crates/heartwood-bench/src/table.rs` still lists C26/grid7x4x4 as a case that goes wrong. It is right now, so the name can be taken out of `KNOWN`.
- Clippy refuses a closure in `crates/heartwood/tests/lattice.rs`, line 374.

## The functions with the most instructions

**C1**: 162,713 instructions, 106 allocations of 18,356 bytes, 43,856 bytes copied in 157 copies.

| Instructions | Share | Function |
|---:|---:|---|
| 16,256 | 10.0% | `<topo::chart::LoopChart>::column_in` |
| 8,134 | 5.0% | `_int_malloc` |
| 8,072 | 5.0% | `__memcpy_avx_unaligned_erms` |
| 7,599 | 4.7% | `topo::chart::build` |
| 6,994 | 4.3% | `libm::math::sincos::sincos` |
| 6,519 | 4.0% | `boolean::split::split_face` |
| 6,074 | 3.7% | `<geom::curve::Curve>::eval` |
| 5,635 | 3.5% | `libm::math::rem_pio2::rem_pio2` |
| 5,080 | 3.1% | `round` |
| 4,904 | 3.0% | `<geom::surface::Surface>::invert` |
| 4,495 | 2.8% | `_int_free` |
| 4,385 | 2.7% | `malloc` |
| 4,003 | 2.5% | `boolean::sew::sew` |
| 3,613 | 2.2% | `<std::sync::once::Once>::call_once_force::<<std::sync::once_lock::OnceLock<math::aabb::Aabb>>::initialize<<std` |
| 3,410 | 2.1% | `topo::chart::build::{closure#5}` |
| 2,586 | 1.6% | `core::slice::sort::shared::smallsort::insertion_sort_shift_left::<topo::chart::Hit, <[topo::chart::Hit]>::sort` |
| 2,488 | 1.5% | `<topo::chart::Chart>::groups` |
| 2,484 | 1.5% | `topo::chart::push_split::..` |
| 2,387 | 1.5% | `free` |
| 2,207 | 1.4% | `<boolean::sew::Sew>::merge_faces` |

**C4/N4/seq**: 2,582,394 instructions, 1,781 allocations of 311,424 bytes, 673,648 bytes copied in 2,511 copies.

| Instructions | Share | Function |
|---:|---:|---|
| 254,072 | 9.8% | `<topo::chart::LoopChart>::column_in` |
| 126,124 | 4.9% | `boolean::split::split_face` |
| 124,477 | 4.8% | `__memcpy_avx_unaligned_erms` |
| 111,904 | 4.3% | `libm::math::sincos::sincos` |
| 91,344 | 3.5% | `topo::chart::build` |
| 90,521 | 3.5% | `_int_free` |
| 90,160 | 3.5% | `libm::math::rem_pio2::rem_pio2` |
| 89,024 | 3.4% | `<geom::curve::Curve>::eval` |
| 81,280 | 3.1% | `round` |
| 74,056 | 2.9% | `boolean::sew::sew` |
| 71,890 | 2.8% | `malloc` |
| 69,215 | 2.7% | `_int_malloc` |
| 68,624 | 2.7% | `<geom::surface::Surface>::invert` |
| 46,934 | 1.8% | `free` |
| 41,360 | 1.6% | `topo::chart::build::{closure#5}` |
| 39,808 | 1.5% | `<topo::chart::Chart>::groups` |
| 38,118 | 1.5% | `<std::sync::once::Once>::call_once_force::<<std::sync::once_lock::OnceLock<math::aabb::Aabb>>::initialize<<std` |
| 36,932 | 1.4% | `boolean::label::states` |
| 35,340 | 1.4% | `<boolean::sew::Sew>::merge_faces` |
| 35,008 | 1.4% | `<boolean::label::Around>::state` |

**C4/N4/multi**: 2,346,311 instructions, 701 allocations of 264,452 bytes, 519,320 bytes copied in 1,850 copies.

| Instructions | Share | Function |
|---:|---:|---|
| 277,872 | 11.8% | `<topo::chart::LoopChart>::column_in` |
| 125,072 | 5.3% | `<bvh::Bvh>::visit_nearest::<<topo::chart::Chart>::column_below::{closure#2}, <topo::chart::Chart>::column_belo` |
| 111,904 | 4.8% | `libm::math::sincos::sincos` |
| 97,705 | 4.2% | `__memcpy_avx_unaligned_erms` |
| 94,391 | 4.0% | `_int_malloc` |
| 91,344 | 3.9% | `topo::chart::build` |
| 90,160 | 3.8% | `libm::math::rem_pio2::rem_pio2` |
| 86,984 | 3.7% | `<geom::curve::Curve>::eval` |
| 81,280 | 3.5% | `round` |
| 77,162 | 3.3% | `boolean::split::split_face` |
| 71,932 | 3.1% | `core::slice::sort::shared::smallsort::insertion_sort_shift_left::<topo::chart::Hit, <[topo::chart::Hit]>::sort` |
| 67,394 | 2.9% | `<geom::surface::Surface>::invert` |
| 44,328 | 1.9% | `<topo::chart::Chart>::groups` |
| 41,360 | 1.8% | `topo::chart::build::{closure#5}` |
| 35,008 | 1.5% | `<boolean::label::Around>::state` |
| 34,224 | 1.5% | `topo::chart::push_split::..` |
| 33,498 | 1.4% | `<core::iter::adapters::map::Map<core::slice::iter::Iter<smallvec::SmallVec<[(u32, bool); 4]>>, boolean::split:` |
| 33,156 | 1.4% | `_int_free` |
| 30,976 | 1.3% | `<geom::curve::Curve>::bbox::{closure#0}` |
| 30,768 | 1.3% | `libm::math::atan2::atan2` |

**C4/N32/seq**: 578,412,246 instructions, 118,694 allocations of 138,027,352 bytes, 43,903,864 bytes copied in 165,213 copies.

| Instructions | Share | Function |
|---:|---:|---|
| 101,126,380 | 17.5% | `boolean::split::split_face` |
| 51,548,128 | 8.9% | `<std::sync::once::Once>::call_once_force::<<std::sync::once_lock::OnceLock<alloc::sync::Arc<topo::chart::Chart` |
| 41,044,978 | 7.1% | `<smallvec::SmallVec<[topo::body::Loop; 1]> as core::iter::traits::collect::Extend<topo::body::Loop>>::extend::` |
| 39,050,238 | 6.8% | `<core::iter::adapters::chain::Chain<smallvec::IntoIter<[topo::body::Loop; 1]>, core::iter::adapters::map::Map<` |
| 31,861,262 | 5.5% | `boolean::sew::sew` |
| 31,612,944 | 5.5% | `<topo::body::Body>::loop_chart` |
| 27,201,088 | 4.7% | `<topo::chart::LoopChart>::column_in` |
| 15,276,072 | 2.6% | `<smallvec::SmallVec<[alloc::sync::Arc<topo::chart::LoopChart>; 1]> as core::iter::traits::collect::Extend<allo` |
| 14,434,966 | 2.5% | `<topo::chart::Chart>::locate` |
| 14,000,448 | 2.4% | `<smallvec::SmallVec<[topo::body::Loop; 2]> as core::iter::traits::collect::Extend<topo::body::Loop>>::extend::` |
| 13,644,774 | 2.4% | `core::ptr::drop_glue::<topo::body::Loop>` |
| 11,047,934 | 1.9% | `<topo::chart::Chart>::fins_near::..` |
| 10,366,458 | 1.8% | `<topo::chart::Chart>::side` |
| 8,685,488 | 1.5% | `<smallvec::SmallVec<[alloc::sync::Arc<topo::chart::LoopChart>; 1]> as core::ops::drop::Drop>::drop` |
| 8,265,650 | 1.4% | `__memcpy_avx_unaligned_erms` |
| 7,927,477 | 1.4% | `_int_malloc` |
| 7,406,506 | 1.3% | `<smallvec::SmallVec<[topo::body::Loop; 2]> as core::ops::drop::Drop>::drop` |
| 7,344,260 | 1.3% | `core::slice::sort::unstable::ipnsort::<u32, <u32 as core::cmp::PartialOrd>::lt>` |
| 7,161,856 | 1.2% | `libm::math::sincos::sincos` |
| 7,055,690 | 1.2% | `<bvh::Tree>::build` |

**C4/N32/multi**: 173,096,503 instructions, 32,460 allocations of 17,428,349 bytes, 32,332,666 bytes copied in 114,840 copies.

| Instructions | Share | Function |
|---:|---:|---|
| 18,827,952 | 10.9% | `<topo::chart::LoopChart>::column_in` |
| 14,304,448 | 8.3% | `<bvh::Bvh>::visit_nearest::<<topo::chart::Chart>::column_below::{closure#2}, <topo::chart::Chart>::column_belo` |
| 7,161,856 | 4.1% | `libm::math::sincos::sincos` |
| 7,140,821 | 4.1% | `__memcpy_avx_unaligned_erms` |
| 5,770,240 | 3.3% | `libm::math::rem_pio2::rem_pio2` |
| 5,719,008 | 3.3% | `topo::chart::build` |
| 5,615,008 | 3.2% | `core::slice::sort::shared::smallsort::insertion_sort_shift_left::<topo::chart::Hit, <[topo::chart::Hit]>::sort` |
| 5,524,136 | 3.2% | `<geom::curve::Curve>::eval` |
| 5,278,217 | 3.0% | `<bvh::Tree>::build` |
| 5,201,920 | 3.0% | `round` |
| 5,184,678 | 3.0% | `boolean::split::split_face` |
| 4,705,246 | 2.7% | `_int_malloc` |
| 4,295,519 | 2.5% | `core::slice::sort::unstable::quicksort::partition::<(math::aabb::Aabb, u32), <[(math::aabb::Aabb, u32)]>::sele` |
| 4,266,722 | 2.5% | `<geom::surface::Surface>::invert` |
| 3,656,461 | 2.1% | `<bvh::Bvh>::build` |
| 2,848,416 | 1.6% | `<topo::chart::Chart>::groups` |
| 2,591,600 | 1.5% | `topo::chart::build::{closure#5}` |
| 2,347,837 | 1.4% | `<core::iter::adapters::map::Map<alloc::collections::btree::set::Range.., <boolean::arrange::Rings>::near::{clo` |
| 2,240,512 | 1.3% | `<boolean::label::Around>::state` |
| 2,167,152 | 1.3% | `topo::chart::push_split::..` |

**C5**: 914,482 instructions, 113 allocations of 297,756 bytes, 41,736 bytes copied in 158 copies.

| Instructions | Share | Function |
|---:|---:|---|
| 196,803 | 21.5% | `boolean::split::split_face` |
| 100,051 | 10.9% | `<std::sync::once::Once>::call_once_force::<<std::sync::once_lock::OnceLock<alloc::sync::Arc<topo::chart::Chart` |
| 80,058 | 8.8% | `<smallvec::SmallVec<[topo::body::Loop; 1]> as core::iter::traits::collect::Extend<topo::body::Loop>>::extend::` |
| 76,060 | 8.3% | `<core::iter::adapters::chain::Chain<smallvec::IntoIter<[topo::body::Loop; 1]>, core::iter::adapters::map::Map<` |
| 72,387 | 7.9% | `<std::sync::once::Once>::call_once_force::<<std::sync::once_lock::OnceLock<math::aabb::Aabb>>::initialize<<std` |
| 61,622 | 6.7% | `<topo::body::Body>::loop_chart` |
| 58,133 | 6.4% | `boolean::sew::sew` |
| 29,268 | 3.2% | `<smallvec::SmallVec<[alloc::sync::Arc<topo::chart::LoopChart>; 1]> as core::iter::traits::collect::Extend<allo` |
| 26,997 | 3.0% | `<smallvec::SmallVec<[topo::body::Loop; 2]> as core::iter::traits::collect::Extend<topo::body::Loop>>::extend::` |
| 19,238 | 2.1% | `<topo::chart::Chart>::locate` |
| 15,170 | 1.7% | `<topo::chart::Chart>::side` |
| 14,932 | 1.6% | `<topo::chart::Chart>::fins_near::..` |
| 14,750 | 1.6% | `<topo::chart::LoopChart>::column_in` |
| 14,350 | 1.6% | `core::slice::sort::unstable::ipnsort::<u32, <u32 as core::cmp::PartialOrd>::lt>` |
| 7,670 | 0.8% | `__memcpy_avx_unaligned_erms` |
| 6,994 | 0.8% | `libm::math::sincos::sincos` |
| 6,646 | 0.7% | `_int_malloc` |
| 5,946 | 0.7% | `<smallvec::SmallVec<[boolean::sew::Old; 2]> as core::iter::traits::collect::Extend<boolean::sew::Old>>::extend` |
| 5,635 | 0.6% | `libm::math::rem_pio2::rem_pio2` |
| 5,583 | 0.6% | `topo::chart::build` |

**C14/gap/1e-9**: 415,237 instructions, 206 allocations of 63,136 bytes, 75,296 bytes copied in 257 copies.

| Instructions | Share | Function |
|---:|---:|---|
| 26,415 | 6.4% | `boolean::arrange::arrange` |
| 22,079 | 5.3% | `_int_malloc` |
| 15,006 | 3.6% | `__memcpy_avx_unaligned_erms` |
| 13,824 | 3.3% | `<geom::curve::Curve>::eval` |
| 12,756 | 3.1% | `topo::chart::build` |
| 10,323 | 2.5% | `<topo::chart::Chart>::fins_near::..` |
| 10,161 | 2.4% | `boolean::sew::sew` |
| 7,942 | 1.9% | `_int_free` |
| 7,519 | 1.8% | `malloc` |
| 7,454 | 1.8% | `<core::iter::adapters::map::Map<core::slice::iter::Iter<boolean::arrange::AEdge>, ..::close_edges::{closure#2}` |
| 7,362 | 1.8% | `<topo::chart::LoopChart>::column_in` |
| 7,320 | 1.8% | `<geom::surface::Surface>::near` |
| 7,041 | 1.7% | `<boolean::sew::Sew>::merge_faces` |
| 6,625 | 1.6% | `math::poly::find_root_to::..` |
| 6,616 | 1.6% | `core::slice::sort::unstable::quicksort::quicksort::<(u32, u32, bool), ..::lt>` |
| 6,391 | 1.5% | `<topo::chart::LoopChart>::new::<core::iter::adapters::map::Map<core::slice::iter::Iter<topo::body::Fin>, <topo` |
| 6,273 | 1.5% | `<geom::surface::Surface>::invert` |
| 6,090 | 1.5% | `boolean::arrange::box_may_touch` |
| 5,720 | 1.4% | `topo::chart::build::{closure#5}` |
| 5,528 | 1.3% | `..::edge_edges` |

**C14/overlap/1e-9**: 415,332 instructions, 206 allocations of 63,136 bytes, 75,296 bytes copied in 257 copies.

| Instructions | Share | Function |
|---:|---:|---|
| 26,415 | 6.4% | `boolean::arrange::arrange` |
| 22,079 | 5.3% | `_int_malloc` |
| 15,004 | 3.6% | `__memcpy_avx_unaligned_erms` |
| 13,824 | 3.3% | `<geom::curve::Curve>::eval` |
| 12,744 | 3.1% | `topo::chart::build` |
| 10,323 | 2.5% | `<topo::chart::Chart>::fins_near::..` |
| 10,161 | 2.4% | `boolean::sew::sew` |
| 7,942 | 1.9% | `_int_free` |
| 7,519 | 1.8% | `malloc` |
| 7,454 | 1.8% | `<core::iter::adapters::map::Map<core::slice::iter::Iter<boolean::arrange::AEdge>, ..::close_edges::{closure#2}` |
| 7,362 | 1.8% | `<topo::chart::LoopChart>::column_in` |
| 7,320 | 1.8% | `<geom::surface::Surface>::near` |
| 7,041 | 1.7% | `<boolean::sew::Sew>::merge_faces` |
| 6,616 | 1.6% | `core::slice::sort::unstable::quicksort::quicksort::<(u32, u32, bool), ..::lt>` |
| 6,391 | 1.5% | `<topo::chart::LoopChart>::new::<core::iter::adapters::map::Map<core::slice::iter::Iter<topo::body::Fin>, <topo` |
| 6,384 | 1.5% | `math::poly::find_root_to::..` |
| 6,273 | 1.5% | `<geom::surface::Surface>::invert` |
| 6,090 | 1.5% | `boolean::arrange::box_may_touch` |
| 5,720 | 1.4% | `topo::chart::build::{closure#5}` |
| 5,528 | 1.3% | `..::edge_edges` |

**C14/step/1e-9**: 842,629 instructions, 308 allocations of 115,304 bytes, 140,280 bytes copied in 561 copies.

| Instructions | Share | Function |
|---:|---:|---|
| 52,819 | 6.3% | `boolean::arrange::arrange` |
| 33,854 | 4.0% | `_int_malloc` |
| 33,181 | 3.9% | `boolean::split::trace` |
| 32,252 | 3.8% | `<geom::curve::Curve>::eval` |
| 28,262 | 3.4% | `__memcpy_avx_unaligned_erms` |
| 27,522 | 3.3% | `topo::chart::build` |
| 24,170 | 2.9% | `boolean::split::split_face` |
| 20,056 | 2.4% | `..::edge_edges` |
| 20,003 | 2.4% | `boolean::sew::sew` |
| 17,988 | 2.1% | `<boolean::sew::Sew>::merge_faces` |
| 17,077 | 2.0% | `<topo::chart::Chart>::fins_near::..` |
| 14,724 | 1.7% | `<topo::chart::LoopChart>::column_in` |
| 13,826 | 1.6% | `core::slice::sort::shared::smallsort::insertion_sort_shift_left::<(u32, u32, u8, bool, u32), ..::lt>` |
| 13,392 | 1.6% | `<geom::surface::Surface>::near` |
| 13,377 | 1.6% | `core::slice::sort::unstable::quicksort::quicksort::<(u32, u32, bool), ..::lt>` |
| 13,148 | 1.6% | `_int_free` |
| 12,628 | 1.5% | `<geom::surface::Surface>::invert` |
| 12,320 | 1.5% | `topo::chart::build::{closure#5}` |
| 12,180 | 1.4% | `<core::iter::adapters::map::Map<core::slice::iter::Iter<boolean::arrange::AEdge>, ..::close_edges::{closure#2}` |
| 11,251 | 1.3% | `malloc` |

**C14/gap/1e-7**: 423,570 instructions, 206 allocations of 63,136 bytes, 76,080 bytes copied in 259 copies.

| Instructions | Share | Function |
|---:|---:|---|
| 26,410 | 6.2% | `boolean::arrange::arrange` |
| 22,079 | 5.2% | `_int_malloc` |
| 15,354 | 3.6% | `<geom::curve::Curve>::eval` |
| 15,136 | 3.6% | `__memcpy_avx_unaligned_erms` |
| 12,696 | 3.0% | `topo::chart::build` |
| 11,342 | 2.7% | `math::poly::find_root_to::..` |
| 10,323 | 2.4% | `<topo::chart::Chart>::fins_near::..` |
| 10,161 | 2.4% | `boolean::sew::sew` |
| 8,352 | 2.0% | `<geom::surface::Surface>::near` |
| 7,942 | 1.9% | `_int_free` |
| 7,771 | 1.8% | `<topo::chart::LoopChart>::column_in` |
| 7,519 | 1.8% | `malloc` |
| 7,454 | 1.8% | `<core::iter::adapters::map::Map<core::slice::iter::Iter<boolean::arrange::AEdge>, ..::close_edges::{closure#2}` |
| 7,041 | 1.7% | `<boolean::sew::Sew>::merge_faces` |
| 6,616 | 1.6% | `core::slice::sort::unstable::quicksort::quicksort::<(u32, u32, bool), ..::lt>` |
| 6,437 | 1.5% | `<geom::surface::Surface>::invert` |
| 6,391 | 1.5% | `<topo::chart::LoopChart>::new::<core::iter::adapters::map::Map<core::slice::iter::Iter<topo::body::Fin>, <topo` |
| 6,090 | 1.4% | `boolean::arrange::box_may_touch` |
| 5,720 | 1.4% | `topo::chart::build::{closure#5}` |
| 5,528 | 1.3% | `..::edge_edges` |

**C14/overlap/1e-7**: 406,912 instructions, 206 allocations of 63,136 bytes, 75,296 bytes copied in 257 copies.

| Instructions | Share | Function |
|---:|---:|---|
| 26,415 | 6.5% | `boolean::arrange::arrange` |
| 22,079 | 5.4% | `_int_malloc` |
| 15,004 | 3.7% | `__memcpy_avx_unaligned_erms` |
| 12,696 | 3.1% | `topo::chart::build` |
| 12,158 | 3.0% | `<geom::curve::Curve>::eval` |
| 10,323 | 2.5% | `<topo::chart::Chart>::fins_near::..` |
| 10,161 | 2.5% | `boolean::sew::sew` |
| 7,942 | 2.0% | `_int_free` |
| 7,519 | 1.8% | `malloc` |
| 7,454 | 1.8% | `<core::iter::adapters::map::Map<core::slice::iter::Iter<boolean::arrange::AEdge>, ..::close_edges::{closure#2}` |
| 7,362 | 1.8% | `<topo::chart::LoopChart>::column_in` |
| 7,041 | 1.7% | `<boolean::sew::Sew>::merge_faces` |
| 6,616 | 1.6% | `core::slice::sort::unstable::quicksort::quicksort::<(u32, u32, bool), ..::lt>` |
| 6,391 | 1.6% | `<topo::chart::LoopChart>::new::<core::iter::adapters::map::Map<core::slice::iter::Iter<topo::body::Fin>, <topo` |
| 6,273 | 1.5% | `<geom::surface::Surface>::invert` |
| 6,144 | 1.5% | `<geom::surface::Surface>::near` |
| 6,090 | 1.5% | `boolean::arrange::box_may_touch` |
| 5,720 | 1.4% | `topo::chart::build::{closure#5}` |
| 5,528 | 1.4% | `..::edge_edges` |
| 5,342 | 1.3% | `<std::sync::once::Once>::call_once_force::<<std::sync::once_lock::OnceLock<math::aabb::Aabb>>::initialize<<std` |

**C14/step/1e-7**: 1,548,911 instructions, 509 allocations of 208,982 bytes, 249,356 bytes copied in 988 copies.

| Instructions | Share | Function |
|---:|---:|---|
| 102,712 | 6.6% | `boolean::arrange::arrange` |
| 66,376 | 4.3% | `<geom::curve::Curve>::eval` |
| 56,400 | 3.6% | `boolean::split::trace` |
| 51,071 | 3.3% | `__memcpy_avx_unaligned_erms` |
| 51,042 | 3.3% | `_int_malloc` |
| 49,972 | 3.2% | `boolean::split::split_face` |
| 42,859 | 2.8% | `topo::chart::build` |
| 34,373 | 2.2% | `..::edge_edges` |
| 34,335 | 2.2% | `<topo::chart::LoopChart>::column_in` |
| 34,322 | 2.2% | `<topo::chart::Chart>::fins_near::..` |
| 31,440 | 2.0% | `<geom::surface::Surface>::near` |
| 26,574 | 1.7% | `core::slice::sort::unstable::quicksort::quicksort::<(u32, u32, bool), ..::lt>` |
| 25,111 | 1.6% | `<core::iter::adapters::map::Map<core::slice::iter::Iter<boolean::arrange::AEdge>, ..::close_edges::{closure#2}` |
| 23,140 | 1.5% | `_int_free` |
| 22,919 | 1.5% | `<geom::surface::Surface>::invert` |
| 22,237 | 1.4% | `core::slice::sort::shared::smallsort::insertion_sort_shift_left::<(u32, u32, u8, bool, u32), ..::lt>` |
| 21,310 | 1.4% | `<topo::chart::Chart>::locate` |
| 21,266 | 1.4% | `boolean::split::split` |
| 20,614 | 1.3% | `<boolean::label::Around>::state` |
| 20,471 | 1.3% | `boolean::sew::sew` |

**C14/gap/1e-5**: 334,798 instructions, 182 allocations of 59,998 bytes, 69,928 bytes copied in 235 copies.

| Instructions | Share | Function |
|---:|---:|---|
| 23,557 | 7.0% | `boolean::arrange::arrange` |
| 18,989 | 5.7% | `_int_malloc` |
| 13,811 | 4.1% | `__memcpy_avx_unaligned_erms` |
| 10,756 | 3.2% | `topo::chart::build` |
| 10,131 | 3.0% | `<topo::chart::Chart>::fins_near::..` |
| 10,050 | 3.0% | `<geom::curve::Curve>::eval` |
| 9,269 | 2.8% | `boolean::sew::sew` |
| 7,426 | 2.2% | `<core::iter::adapters::map::Map<core::slice::iter::Iter<boolean::arrange::AEdge>, ..::close_edges::{closure#2}` |
| 6,860 | 2.0% | `<boolean::sew::Sew>::merge_faces` |
| 6,649 | 2.0% | `_int_free` |
| 6,562 | 2.0% | `malloc` |
| 6,554 | 2.0% | `boolean::arrange::box_may_touch` |
| 6,405 | 1.9% | `math::poly::find_root_to::..` |
| 6,391 | 1.9% | `<topo::chart::LoopChart>::new::<core::iter::adapters::map::Map<core::slice::iter::Iter<topo::body::Fin>, <topo` |
| 5,448 | 1.6% | `<geom::surface::Surface>::near` |
| 5,324 | 1.6% | `<std::sync::once::Once>::call_once_force::<<std::sync::once_lock::OnceLock<math::aabb::Aabb>>::initialize<<std` |
| 4,976 | 1.5% | `core::slice::sort::unstable::quicksort::quicksort::<(u32, u32, bool), ..::lt>` |
| 4,840 | 1.4% | `topo::chart::build::{closure#5}` |
| 4,834 | 1.4% | `math::poly::zeros::..` |
| 4,592 | 1.4% | `<geom::surface::Surface>::invert` |

**C14/overlap/1e-5**: 531,519 instructions, 240 allocations of 77,734 bytes, 103,192 bytes copied in 385 copies.

| Instructions | Share | Function |
|---:|---:|---|
| 30,497 | 5.7% | `boolean::arrange::arrange` |
| 26,377 | 5.0% | `_int_malloc` |
| 20,628 | 3.9% | `topo::chart::build` |
| 20,363 | 3.8% | `__memcpy_avx_unaligned_erms` |
| 19,712 | 3.7% | `<geom::curve::Curve>::eval` |
| 18,120 | 3.4% | `boolean::split::trace` |
| 15,074 | 2.8% | `boolean::split::split_face` |
| 13,906 | 2.6% | `<topo::chart::LoopChart>::column_in` |
| 12,588 | 2.4% | `math::poly::find_root_to::..` |
| 11,378 | 2.1% | `boolean::sew::sew` |
| 10,547 | 2.0% | `<topo::chart::Chart>::fins_near::..` |
| 10,373 | 2.0% | `<geom::surface::Surface>::invert` |
| 9,240 | 1.7% | `topo::chart::build::{closure#5}` |
| 9,046 | 1.7% | `malloc` |
| 9,024 | 1.7% | `_int_free` |
| 8,685 | 1.6% | `<boolean::sew::Sew>::merge_faces` |
| 8,567 | 1.6% | `<core::iter::adapters::map::Map<core::slice::iter::Iter<boolean::arrange::AEdge>, ..::close_edges::{closure#2}` |
| 7,976 | 1.5% | `boolean::split::split` |
| 7,872 | 1.5% | `<geom::surface::Surface>::near` |
| 6,554 | 1.2% | `boolean::arrange::box_may_touch` |

**C14/step/1e-5**: 849,834 instructions, 317 allocations of 119,958 bytes, 146,896 bytes copied in 584 copies.

| Instructions | Share | Function |
|---:|---:|---|
| 50,292 | 5.9% | `boolean::arrange::arrange` |
| 35,253 | 4.1% | `_int_malloc` |
| 33,797 | 4.0% | `boolean::split::trace` |
| 32,616 | 3.8% | `<geom::curve::Curve>::eval` |
| 29,493 | 3.5% | `__memcpy_avx_unaligned_erms` |
| 28,536 | 3.4% | `topo::chart::build` |
| 25,112 | 3.0% | `boolean::split::split_face` |
| 20,471 | 2.4% | `boolean::sew::sew` |
| 19,122 | 2.3% | `<topo::chart::LoopChart>::column_in` |
| 17,037 | 2.0% | `<topo::chart::Chart>::fins_near::..` |
| 14,531 | 1.7% | `<boolean::sew::Sew>::merge_faces` |
| 14,350 | 1.7% | `<geom::surface::Surface>::invert` |
| 14,238 | 1.7% | `core::slice::sort::shared::smallsort::insertion_sort_shift_left::<(u32, u32, u8, bool, u32), ..::lt>` |
| 14,150 | 1.7% | `..::edge_edges` |
| 13,107 | 1.5% | `<core::iter::adapters::map::Map<core::slice::iter::Iter<boolean::arrange::AEdge>, ..::close_edges::{closure#2}` |
| 13,056 | 1.5% | `<geom::surface::Surface>::near` |
| 12,803 | 1.5% | `_int_free` |
| 12,760 | 1.5% | `topo::chart::build::{closure#5}` |
| 12,615 | 1.5% | `math::poly::find_root_to::..` |
| 11,576 | 1.4% | `malloc` |

**C14/gap/1e-3**: 342,702 instructions, 182 allocations of 59,998 bytes, 69,928 bytes copied in 235 copies.

| Instructions | Share | Function |
|---:|---:|---|
| 23,557 | 6.9% | `boolean::arrange::arrange` |
| 18,989 | 5.5% | `_int_malloc` |
| 13,811 | 4.0% | `__memcpy_avx_unaligned_erms` |
| 11,716 | 3.4% | `<geom::curve::Curve>::eval` |
| 11,483 | 3.4% | `math::poly::find_root_to::..` |
| 10,740 | 3.1% | `topo::chart::build` |
| 10,131 | 3.0% | `<topo::chart::Chart>::fins_near::..` |
| 9,269 | 2.7% | `boolean::sew::sew` |
| 7,426 | 2.2% | `<core::iter::adapters::map::Map<core::slice::iter::Iter<boolean::arrange::AEdge>, ..::close_edges::{closure#2}` |
| 6,860 | 2.0% | `<boolean::sew::Sew>::merge_faces` |
| 6,649 | 1.9% | `_int_free` |
| 6,624 | 1.9% | `<geom::surface::Surface>::near` |
| 6,562 | 1.9% | `malloc` |
| 6,554 | 1.9% | `boolean::arrange::box_may_touch` |
| 6,391 | 1.9% | `<topo::chart::LoopChart>::new::<core::iter::adapters::map::Map<core::slice::iter::Iter<topo::body::Fin>, <topo` |
| 5,324 | 1.6% | `<std::sync::once::Once>::call_once_force::<<std::sync::once_lock::OnceLock<math::aabb::Aabb>>::initialize<<std` |
| 4,976 | 1.5% | `core::slice::sort::unstable::quicksort::quicksort::<(u32, u32, bool), ..::lt>` |
| 4,840 | 1.4% | `topo::chart::build::{closure#5}` |
| 4,834 | 1.4% | `math::poly::zeros::..` |
| 4,592 | 1.3% | `<geom::surface::Surface>::invert` |

**C14/overlap/1e-3**: 537,735 instructions, 240 allocations of 77,734 bytes, 102,808 bytes copied in 379 copies.

| Instructions | Share | Function |
|---:|---:|---|
| 30,497 | 5.7% | `boolean::arrange::arrange` |
| 26,377 | 4.9% | `_int_malloc` |
| 20,970 | 3.9% | `<geom::curve::Curve>::eval` |
| 20,580 | 3.8% | `topo::chart::build` |
| 20,271 | 3.8% | `__memcpy_avx_unaligned_erms` |
| 18,033 | 3.4% | `boolean::split::trace` |
| 16,771 | 3.1% | `math::poly::find_root_to::..` |
| 15,074 | 2.8% | `boolean::split::split_face` |
| 13,906 | 2.6% | `<topo::chart::LoopChart>::column_in` |
| 11,378 | 2.1% | `boolean::sew::sew` |
| 10,547 | 2.0% | `<topo::chart::Chart>::fins_near::..` |
| 10,373 | 1.9% | `<geom::surface::Surface>::invert` |
| 9,240 | 1.7% | `topo::chart::build::{closure#5}` |
| 9,046 | 1.7% | `malloc` |
| 9,024 | 1.7% | `_int_free` |
| 8,760 | 1.6% | `<geom::surface::Surface>::near` |
| 8,685 | 1.6% | `<boolean::sew::Sew>::merge_faces` |
| 8,567 | 1.6% | `<core::iter::adapters::map::Map<core::slice::iter::Iter<boolean::arrange::AEdge>, ..::close_edges::{closure#2}` |
| 7,976 | 1.5% | `boolean::split::split` |
| 6,554 | 1.2% | `boolean::arrange::box_may_touch` |

**C14/step/1e-3**: 850,558 instructions, 317 allocations of 119,958 bytes, 146,896 bytes copied in 584 copies.

| Instructions | Share | Function |
|---:|---:|---|
| 50,292 | 5.9% | `boolean::arrange::arrange` |
| 35,253 | 4.1% | `_int_malloc` |
| 33,797 | 4.0% | `boolean::split::trace` |
| 32,650 | 3.8% | `<geom::curve::Curve>::eval` |
| 29,493 | 3.5% | `__memcpy_avx_unaligned_erms` |
| 28,524 | 3.4% | `topo::chart::build` |
| 25,112 | 3.0% | `boolean::split::split_face` |
| 20,471 | 2.4% | `boolean::sew::sew` |
| 19,122 | 2.2% | `<topo::chart::LoopChart>::column_in` |
| 17,037 | 2.0% | `<topo::chart::Chart>::fins_near::..` |
| 14,531 | 1.7% | `<boolean::sew::Sew>::merge_faces` |
| 14,350 | 1.7% | `<geom::surface::Surface>::invert` |
| 14,238 | 1.7% | `core::slice::sort::shared::smallsort::insertion_sort_shift_left::<(u32, u32, u8, bool, u32), ..::lt>` |
| 14,150 | 1.7% | `..::edge_edges` |
| 13,107 | 1.5% | `<core::iter::adapters::map::Map<core::slice::iter::Iter<boolean::arrange::AEdge>, ..::close_edges::{closure#2}` |
| 13,080 | 1.5% | `<geom::surface::Surface>::near` |
| 12,843 | 1.5% | `math::poly::find_root_to::..` |
| 12,803 | 1.5% | `_int_free` |
| 12,760 | 1.5% | `topo::chart::build::{closure#5}` |
| 11,576 | 1.4% | `malloc` |

**C20/assembly1000**: 18,784,438 instructions, 5,871 allocations of 1,762,905 bytes, 787,786 bytes copied in 4,750 copies.

| Instructions | Share | Function |
|---:|---:|---|
| 2,407,304 | 12.8% | `<topo::region::Places>::new` |
| 1,595,430 | 8.5% | `<topo::region::Places>::edges_near::..` |
| 1,498,844 | 8.0% | `<bvh::Tree>::near_box::<<relate::group::Group>::clashes::{closure#1}>` |
| 1,180,990 | 6.3% | `<bvh::Tree>::build` |
| 887,640 | 4.7% | `<std::sync::once::Once>::call_once_force::<<std::sync::once_lock::OnceLock<math::aabb::Aabb>>::initialize<<std` |
| 846,828 | 4.5% | `<topo::body::Body>::locate` |
| 813,402 | 4.3% | `<bvh::Index>::along::<query::by_ray::{closure#0}>::{closure#2}` |
| 763,559 | 4.1% | `_int_malloc` |
| 604,800 | 3.2% | `<bvh::Index>::near::..::{closure#1}` |
| 581,240 | 3.1% | `<geom::curve::Curve>::eval` |
| 568,040 | 3.0% | `query::closest_within::{closure#2}` |
| 567,918 | 3.0% | `query::by_ray::{closure#0}` |
| 535,140 | 2.8% | `query::nearest_on` |
| 440,640 | 2.3% | `query::on_edge` |
| 392,526 | 2.1% | `relate::decide::between` |
| 384,449 | 2.0% | `<[usize; 3]>::try_map::<core::ops::try_trait::NeverShortCircuit.., ..::wrap_mut_1<usize, <bvh::NearBox>::new::` |
| 363,168 | 1.9% | `query::by_ray` |
| 355,564 | 1.9% | `malloc` |
| 354,219 | 1.9% | `<std::sys::sync::once::futex::Once>::call` |
| 305,640 | 1.6% | `<bvh::Index>::near::..` |

**gears/gear_with_hub**: 3,630,609 instructions, 1,106 allocations of 386,907 bytes, 344,508 bytes copied in 1,463 copies.

| Instructions | Share | Function |
|---:|---:|---|
| 212,190 | 5.8% | `geom::section::slide` |
| 169,825 | 4.7% | `libm::math::sincos::sincos` |
| 165,794 | 4.6% | `<geom::section::SectionCurve>::place` |
| 165,450 | 4.6% | `<geom::surface::Surface>::near` |
| 130,094 | 3.6% | `<topo::chart::LoopChart>::column_in` |
| 123,153 | 3.4% | `<bvh::Tree>::build` |
| 110,382 | 3.0% | `_int_malloc` |
| 98,429 | 2.7% | `libm::math::rem_pio2::rem_pio2` |
| 95,612 | 2.6% | `<geom::section::SectionCurve>::guess_in` |
| 83,745 | 2.3% | `topo::chart::build` |
| 76,791 | 2.1% | `<geom::curve::Curve>::eval` |
| 64,759 | 1.8% | `__memcpy_avx_unaligned_erms` |
| 60,909 | 1.7% | `_int_free` |
| 51,040 | 1.4% | `<topo::store::Store<topo::body::Edge>>::chunk_mut` |
| 50,827 | 1.4% | `<std::sync::once::Once>::call_once_force::<<std::sync::once_lock::OnceLock<math::aabb::Aabb>>::initialize<<std` |
| 50,340 | 1.4% | `round` |
| 46,816 | 1.3% | `<geom::section::SectionCurve>::guess` |
| 46,696 | 1.3% | `<geom::surface::Surface>::invert` |
| 46,290 | 1.3% | `sweep::contact::check` |
| 45,694 | 1.3% | `malloc` |

**housings/gearbox**: 5,250,325 instructions, 2,474 allocations of 735,305 bytes, 868,018 bytes copied in 3,336 copies.

| Instructions | Share | Function |
|---:|---:|---|
| 234,376 | 4.5% | `<geom::curve::Curve>::eval` |
| 221,073 | 4.2% | `boolean::arrange::arrange` |
| 219,110 | 4.2% | `libm::math::sincos::sincos` |
| 184,275 | 3.5% | `_int_malloc` |
| 172,276 | 3.3% | `__memcpy_avx_unaligned_erms` |
| 161,468 | 3.1% | `<topo::chart::LoopChart>::column_in` |
| 159,248 | 3.0% | `libm::math::rem_pio2::rem_pio2` |
| 138,434 | 2.6% | `_int_free` |
| 134,906 | 2.6% | `topo::chart::build` |
| 133,740 | 2.5% | `boolean::split::trace` |
| 110,983 | 2.1% | `boolean::sew::sew` |
| 94,377 | 1.8% | `malloc` |
| 92,795 | 1.8% | `boolean::split::split_face` |
| 73,130 | 1.4% | `<geom::surface::Surface>::invert` |
| 68,482 | 1.3% | `<boolean::sew::Sew>::merge_faces` |
| 65,821 | 1.3% | `free` |
| 65,412 | 1.2% | `<geom::surface::Surface>::near` |
| 62,409 | 1.2% | `<topo::chart::Chart>::fins_near::..` |
| 59,895 | 1.1% | `topo::chart::build::{closure#5}` |
| 58,377 | 1.1% | `<topo::chart::Chart>::locate` |

**pipes/flanged_tee**: 6,305,090 instructions, 1,820 allocations of 497,699 bytes, 734,972 bytes copied in 3,007 copies.

| Instructions | Share | Function |
|---:|---:|---|
| 772,014 | 12.2% | `libm::math::sincos::sincos` |
| 568,497 | 9.0% | `libm::math::rem_pio2::rem_pio2` |
| 353,082 | 5.6% | `<geom::curve::Curve>::eval` |
| 313,327 | 5.0% | `math::poly::isolate::<geom::curve::trig_turning_params<<geom::curve::Curve>::turning_params<<topo::body::EdgeG` |
| 267,015 | 4.2% | `<geom::curve::Curve>::turning_params::..` |
| 260,034 | 4.1% | `<geom::surface::Surface>::implicit` |
| 223,020 | 3.5% | `libm::math::sin::sin` |
| 183,553 | 2.9% | `<topo::chart::LoopChart>::column_in` |
| 143,152 | 2.3% | `__memcpy_avx_unaligned_erms` |
| 138,050 | 2.2% | `_int_malloc` |
| 102,590 | 1.6% | `_int_free` |
| 94,489 | 1.5% | `math::poly::find_root::<<topo::chart::LoopChart>::column_in::{closure#1}>` |
| 92,181 | 1.5% | `<geom::surface::Surface>::near` |
| 89,498 | 1.4% | `topo::chart::build` |
| 84,533 | 1.3% | `boolean::arrange::arrange` |
| 82,434 | 1.3% | `libm::math::atan::atan` |
| 72,246 | 1.1% | `malloc` |
| 66,864 | 1.1% | `math::poly::roots_from_values::<geom::curve::trig_turning_params<intersect::branches::stretches<intersect::sur` |
| 62,007 | 1.0% | `intersect::branches::stretches::<intersect::surfaces::Rulings>` |
| 60,966 | 1.0% | `boolean::split::split_face` |
