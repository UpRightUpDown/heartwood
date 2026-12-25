# Heartwood next to the other kernels

The cases are in [bench/baselines/cases.md](../../bench/baselines/cases.md), the kernels in [bench/baselines/rivals.md](../../bench/baselines/rivals.md), and [bench/baselines/README.md](../../bench/baselines/README.md) says how to repeat everything. All numbers are in [bench/baselines/results/table.md](../../bench/baselines/results/table.md).

[Note 09](09-theory-tolerances.md) explains why a wrong solid can pass a validity check and agree with every volume, and [note 15](15-theory-structures.md) what the time of a small change can be at best.

**These are quick runs from 24 December 2026**, with Heartwood at commit 3e52f69 of the branch `kernel`. Four other builds kept the same PC busy, an AMD Ryzen 5 5600X with 6 cores and 16 GB of memory. So the numbers show where to look, and not yet what to claim. The final run comes when the machine is quiet. Processor time on one thread changes by up to a factor of two with the load, and time on the wall by much more. The cases where a rival comes close were measured once more, Heartwood and its rivals one after the other. The other rows come from different hours of the day. Heartwood had the quieter ones, which raises its median factors by a quarter to a half: the one for OpenCASCADE went from 44 to 56 while the kernel stayed as fast.

The goal is to need at most two thirds of the time and memory of every other open source kernel, on every case. A case counts when Heartwood and at least one other kernel get it right, and the best of the others decides.

- **Time against exact kernels.** Heartwood reaches the goal on 108 of 114 cases. The best other exact kernel usually needs more than ten times as long.
- **Time against kernels that work on triangles.** Manifold, CGAL's corefinement and the method of Cherchi come close on solids with only flat faces and few of them. There the triangles are exact too, so it is the same job.
- **Memory while the operation runs.** Heartwood reaches the goal on 97 of 108 cases against exact kernels.
- **Memory of the result.** This is the largest gap. Against exact kernels Heartwood reaches the goal on 18 of 85 cases while the operands are still there, and on 22 of 83 for a result alone.

## Where others are ahead

- **The memory that a result adds** while its operands are still there. OpenCASCADE, arris, anvil-brep, brepkit and cad-kernel share faces, curves and surfaces with the operands, so a cut stores little more than what is new. After C1, arris adds 2.5 kB, OpenCASCADE 4.0 and Heartwood 4.7. For the two boxes of C14/gap/1e-3, which do not touch, OpenCASCADE adds 0.2 kB and Heartwood 6.2. Heartwood shares its tables in chunks and copies a whole chunk where a single face changes, and this costs most on small results.
- **The memory of a result alone.** In the median anvil-brep needs 0.4 times and cad-kernel 0.8 times as much as Heartwood, and OpenCASCADE 1.2 times. After C1, anvil-brep takes 5.0 kB, cad-kernel 8.9 and Heartwood 11.5. For the free-form slabs of C13, OpenCASCADE needs half of what Heartwood needs. The mesh kernels need far less for solids with flat faces: CGAL 3 kB for the two boxes of C14/gap, and Heartwood 21 kB. libigl and the method of Cherchi hand back plain lists of triangles, 1 kB in this case.
- **Rays and points in C16.** Heartwood builds a search tree first, which takes 4 to 19 MB. brepkit and OpenCASCADE take less than 0.3 MB on some of these cases, but need far more time.
- **The section of the sponge, C21/menger2.** brepkit needs 0.10 ms and Heartwood 0.48 ms. The sponge has 414 faces, all of them flat. brepkit cuts each of them to one line segment, and circles to points on them. That is right here, but not where a face has holes: across the plate with 1024 holes brepkit returns an area of 19,236 instead of 1,197.
- **Reading the free-form files of C27.** brepkit and Heartwood need the same time, 2.3 ms.
- **One round hole through a box, C1.** remus needs 0.031 ms and Heartwood 0.033 ms. remus has a path of its own for this case.
- **Cuts of free-form fields, C25.** Heartwood is ahead, but by less than the goal: next.BREP takes 1.3 to 1.4 times as long for two of the three cases.
- **Small solids with flat faces: C2, C3, C14, C9 and the smallest stack of C26.** These operations take about 0.1 ms. Manifold is ahead on C14/step/1e-7, 0.17 ms against 0.20, and needs 1.3 times the time of Heartwood on C3. For the two boxes of C14/gap, which do not touch, CGAL's corefinement and the method of Cherchi need 1.2 to 1.6 times as long as Heartwood. All of these cases are near the goal, and a busy hour can move them to either side of it.
- **Peak memory of small jobs.** The 1000 copies of C24/place and the assembly of C20 make the process of Heartwood grow by 0.4 and 1.9 MB, and that of OpenCASCADE by 0 and 0.35.
- **Long chains on many threads.** Manifold can wait and do all steps of C9/L3/seq at once. On 12 threads this takes 173 ms, and Heartwood needs 212 ms. On one thread Heartwood is far ahead.

## What Heartwood gets wrong

No answer was wrong and no case fails. Two results do not pass Heartwood's own check.

- **A file with coordinates rounded to 5 decimals, C27.** The bracket is read, but its own check says that edge 8 is 4.8e-6 off a face. The file with 6 decimals passes.
- **Stacks of boxes are settled.** Up to commit 7e14cb7, one call that unites all boxes failed for 13 of 478 stacks of up to 20 boxes on a side, C26/grid7x4x4 and C26/grid10 among them. With commit 3e52f69 all 480 come out right, on Linux.
- **Some cases became slower.** The merge a267685, "repairs in the booleans and the face charts", costs time on the same machine and in the same hour: C22/torus takes 1.67 times as long as before, C8/torus*cylinder 1.61, C21/plate32 1.28, C4/N32/multi 1.23, C14/step/1e-7 1.21, C10/cyl+cyl-tangent 1.14, C22/plate32 1.13 and C26/grid6 1.11. The merge 026976b adds a tenth for the two cases with a torus. Without this loss Heartwood would be level with Manifold on C14/step/1e-7. [What made them slower](#what-made-some-cases-slower) names the functions.
- Fillets, chamfers and shells are being built on other branches, so 10 cases wait for them.

The suite [brep-conformance](../../bench/conformance/README.md) has 5,217 cases that others wrote, and finds more. Its README sorts every failure of Heartwood by cause.

## What made some cases slower

Every commit between 7e14cb7 and 3e52f69 that builds was timed on one Linux machine, in turns, and the instructions of each function were counted with callgrind. Commits 298dd05 to 6fe8b79 do not build on their own, so what they changed is seen first in c934540.

- **The two cases with a torus: `Chart::links_at` in `topo/chart.rs`, from commit 26341a6.** This one commit makes C22/torus 1.64 times and C8/torus*cylinder 1.59 times as slow, and nothing else. All of the instructions it adds are in this function (16.86 of 16.89 million for 30 splits of a ring). It runs when several loops of a face on a torus turn at the same `u`, which always happens in a symmetric cut because the loops are mirror images. It then lays two more columns beside that place, at a distance of at most 1e-7. So close to its turning point, a section curve is almost parallel to the column, and the search for the crossing needs many steps: 45 to 103 microseconds for one call, and there are two calls in a cut that takes 260 to 430. The distance is the reason, not the columns. In a trial copy with a distance of 1e-3 instead of 1e-7, C22/torus went from 0.258 to 0.185 ms and C8/torus*cylinder from 0.429 to 0.307. Whether 1e-3 is still close enough to be right has to be shown by the owner of the file, because the strands of a flat turn are further apart there.
- **The tenth in merge 026976b: the closure `above` in `torus_links`, from commit 6ced2af.** It adds columns for each turn to tell the sides of a sharp one, and costs the same two cases about 8%.
- **The plates and stacks: `Arrangement::piece_along` and `piece_on_both` in `boolean/arrange.rs`, from commits 298dd05 and e9d01e7.** The pieces of edges are kept in lists by their two end nodes. A closed ring has no node, so all rings of a body share one list, and each new ring is compared with all earlier ones. The time therefore grows with the square of the number of holes. The cases had at most 1,024 holes and show only the beginning of it. One call that cuts N holes takes:

| Holes | 7e14cb7 | 3e52f69 |
|---:|---:|---:|
| 1,024 | 26 ms | 27 ms |
| 4,096 | 143 ms | 253 ms |
| 9,216 | 328 ms | 1,199 ms |
| 16,384 | 601 ms | 6,037 ms |

## What the others get wrong

Table.md lists every wrong answer with its distance from the right one. These are the ones that say most about a kernel:

- **OpenCASCADE** gets every case right except C19/random, where one of 250 distances is too large. Heartwood found two points that are closer. Of the 500 random pairs it fails 3, and its own check finds 2 of them.
- **springrep** gets no case wrong, and refuses one random pair of 500. It is the most careful of the new kernels, and slow on large bodies.
- **brepkit** has almost every function, but 26 cases are wrong. Its distances between curved solids are far off, for example 5.92 instead of 3.83 for two rods, and on 81 of the 500 random pairs it falls back to a mesh. It says so, but in 47 of these the volumes no longer add up.
- **next.BREP** gets one case wrong, the corners of C11/chamfer-box12, and all 500 random pairs right. Only Heartwood does that as well.
- **SMLib** in its open source form returns 15795 instead of 10800 for C9/L2/multi, and its meshes enclose no volume.
- **Cherchi's method** is exact for triangles, but fails on some solids whose faces or points coincide. In C3 its volume is 13% off.
- **SolidCraft** gets no case wrong, and needs about a hundred times the time of Heartwood.

## Notes on the other kernels

- **A small cut on a large body.** C5 cuts one small hole into a plate that has 1024. Heartwood needs 0.3 ms, OpenCASCADE 224 ms, brepkit 317 ms and Manifold 529 ms. The time of Heartwood follows the size of the change.
- **Cutting one at a time** is the worst case for most kernels. For the 100 holes of C4/N10/seq Heartwood needs 3 ms, remus 53, next.BREP 208, Manifold 465, springrep 584, SMLib 826, cad-kernel 1,027, brepkit 1,141 and OpenCASCADE 1,584. With all 1024 holes of C4/N32/seq only Heartwood ends within the limit on one thread.
- **OpenCASCADE's options.** Without a history and without the check for solids that are inside out, it takes 1.4 times less time in the median. Tight boxes gain 3% in the median. They are up to twice as fast on turned free-form solids, and half as fast on the plate with 1024 holes. Gluing makes stacks of boxes 1.3 to 2.5 times faster. The table takes the best way for each case.
- **Placed copies.** OpenCASCADE keeps one shape and a position for each copy, so 1000 copies take 0.11 MB and 0.9 ms. Heartwood shares the solid as well, and needs 0.13 MB and 0.05 ms. brepkit writes each copy out, which takes 19 MB.
- **Chamfer corners.** OpenCASCADE and others put a flat triangle where three chamfers meet, which gives 22524 instead of 22542. It is a choice of design, and both count as right. next.BREP returns 22560. That is more than the three chamfers leave, and counts as wrong.
- **The tangent hole, C10.** OpenCASCADE returns one solid that is pinched along the line where the hole touches the side face, and its validity check accepts it.
- **Nearly flush faces.** At offsets of 1e-9 and 1e-7, OpenCASCADE joins the two boxes of C14. At 1e-5 and 1e-3 it keeps the gap.
- **Volumes of free-form solids.** OpenCASCADE integrates to the accuracy that it is asked for. The time in C16 is that of its default. To judge a result, the runner asks for 1e-10.
- **Edges without a length.** The rounded block has 48 real edges. OpenCASCADE reports 56, because each of the 8 spherical corners has an edge of zero length.

## Linux

All rivals were also built and run on clean machines of GitHub with Ubuntu, where Heartwood gets the same cases right. This was commit 7e14cb7. Those machines are no good for exact times, but Heartwood ran on each of them as well, so its factor to a rival says something. Everything is two to three times faster there than on the busy PC, and small operations gain most.

- Manifold is ahead of Heartwood on eight of the twelve cases of C14, on most of them by less than a quarter. For C14/step/1e-7 Heartwood needs 2.6 times as long.
- CGAL's corefinement is ahead or level on the four cases of C14/gap, by a quarter at most. The method of Cherchi is close behind Heartwood there.
- remus needs 0.018 ms for C1, and Heartwood 0.020 ms. The four holes of C4/N4/multi, which do not take its path for a single hole, need 21 ms.
- GCC breaks the method of Cherchi, which then crashes on most cases. So it is built with clang on Linux.

So the final run should happen on both systems.

## The random pairs

Each of the 500 pairs of C18 is united, intersected and cut. The volumes have to agree with each other and with a reference that uses no kernel.

| Kernel | Pairs | Wrong | Rejected | Refused | Median in ms | Slowest 1% from, in ms |
|---|---:|---:|---:|---:|---:|---:|
| Heartwood | 500 | 0 | 0 | 0 | 0.16 | 2.1 |
| next.BREP | 500 | 0 | 0 | 0 | 1.7 | 25 |
| springrep | 500 | 0 | 0 | 1 | 2.2 | 83 |
| Manifold | 500 | 0 | 0 | 1 | 8.1 | 308 |
| cad-kernel | 500 | 0 | 3 | 0 | 2.6 | 21 |
| OpenCASCADE | 500 | 1 | 2 | 0 | 14 | 214 |
| SolidCraft | 100 | 0 | 0 | 1 | 27 | 223 |
| anvil-brep | 500 | 0 | 0 | 15 | 5.1 | 227 |
| arris | 100 | 0 | 0 | 9 | 19 | 327 |
| SMLib | 100 | 0 | 2 | 14 | 4.0 | 27 |
| brepkit | 500 | 0 | 81 | 5 | 3.8 | 153 |
| remus | 100 | 2 | 42 | 8 | 7.3 | 303 |
| vcad-kernel | 100 | 3 | 55 | 0 | 31 | 340 |
| truck | 100 | 0 | 0 | 68 | 3.6 | 58 |
| keel | 100 | 0 | 37 | 40 | 4.6 | 246 |
| monstertruck | 100 | 9 | 23 | 68 | 5.4 | 68 |

Rejected are pairs where the kernel says itself that a result is no good: its own check turns the result down, it lists places that it could not work out, or it fell back to a mesh. Nobody is warned of the wrong ones. In these quick runs a pair had 20 s for its 18 booleans, and the others had their first 100 pairs only.

- truck and monstertruck mostly report that they found no result, and keel lists places that it could not work out. Where two solids do not touch, monstertruck returns nothing for the first solid minus the second.
- The bad results of brepkit, remus and vcad-kernel are those where they fall back to a mesh.
- Most of the pairs that SMLib and arris refuse ran out of time, and so did the one of SolidCraft. anvil-brep mostly finds itself that a result is not closed or not valid.

These pairs defeat OpenCASCADE. They are tests of Heartwood now:

| Pair | Solids | What OpenCASCADE returned |
|---:|---|---|
| 109 | Lattice: cylinder r 1, torus R 3 r 1, touching from outside | The union has a volume of -46.65 instead of 71.78. The torus is inside out. The validity check rejects it. |
| 198 | Generic: cylinder, torus | See below. |
| 308 | Generic: sphere, torus | All three volumes are right, but the validity check rejects all three results. |
| 457 | Lattice: tori R 5 r 1 and R 4 r 1 in the same plane | The intersection is empty instead of 37.36, and the union is 100.06 instead of 140.29. The validity check passes both. |

Pair 198 depends on the last digits of the numbers. An earlier runner made both solids at the origin and moved them with a matrix. Then OpenCASCADE returned an empty intersection instead of 29.52, which is 91% of the torus, and the validity check passed it. The runner of today makes the solids where they stand, which changes their place by rounding only, and the same pair comes out right. The union alone looks nearly right in the bad case too (187.94 against 188.02), so only the reference gives the failure away.
