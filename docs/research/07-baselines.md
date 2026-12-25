# Heartwood next to the other kernels

The cases are in [bench/baselines/cases.md](../../bench/baselines/cases.md), the kernels in [bench/baselines/rivals.md](../../bench/baselines/rivals.md), and [bench/baselines/README.md](../../bench/baselines/README.md) says how to repeat everything. All numbers are in [bench/baselines/results/table.md](../../bench/baselines/results/table.md).

[Note 09](09-theory-tolerances.md) explains why a wrong solid can pass a validity check and agree with every volume, and [note 15](15-theory-structures.md) what the time of a small change can be at best.

**These are quick runs from 24 December 2026.** Four other builds kept the same PC busy, an AMD Ryzen 5 5600X with 6 cores and 16 GB of memory. So the numbers show where to look, and not yet what to claim. The final run comes when the machine is quiet. Processor time on one thread changes by up to a factor of two with the load, and time on the wall by much more.

The goal is to need at most two thirds of the time and memory of every other open source kernel, on every case. A case counts when Heartwood and at least one other kernel get it right, and the best of the others decides.

- **Time against exact kernels.** Heartwood reaches the goal on 105 of 112 cases. The best other exact kernel usually needs more than ten times as long.
- **Time against kernels that work on triangles.** Manifold and CGAL's corefinement come close on solids with only flat faces and few of them. There the triangles are exact too, so it is the same job.
- **Memory while the operation runs.** Heartwood reaches the goal on 95 of 106 cases against exact kernels.
- **Memory of the result.** This is the largest gap. Against exact kernels Heartwood reaches the goal on 16 of 83 cases while the operands are still there, and on 21 of 82 for a result alone.

## Where others are ahead

- **The memory that a result adds** while its operands are still there. OpenCASCADE, arris, anvil-brep, brepkit and cad-kernel share faces, curves and surfaces with the operands, so a cut stores little more than what is new. After C1, arris adds 2.5 kB, OpenCASCADE 4.0 and Heartwood 4.7. For the two boxes of C14/gap/1e-3, which do not touch, OpenCASCADE adds 0.2 kB and Heartwood 6.2. Heartwood shares its tables in chunks and copies a whole chunk where a single face changes, and this costs most on small results.
- **The memory of a result alone.** In the median anvil-brep needs 0.4 times and cad-kernel 0.8 times as much as Heartwood, and OpenCASCADE 1.2 times. After C1, anvil-brep takes 5.0 kB, cad-kernel 8.9 and Heartwood 11.5. For the free-form slabs of C13, OpenCASCADE needs half of what Heartwood needs. The mesh kernels need far less for solids with flat faces: CGAL 3 kB for the two boxes of C14/gap, and Heartwood 21 kB. libigl and the method of Cherchi hand back plain lists of triangles, 1 kB in this case.
- **Rays and points in C16.** Heartwood builds a search tree first, which takes 4 to 19 MB. brepkit and OpenCASCADE take less than 0.3 MB on some of these cases, but need far more time.
- **The section of the sponge, C21/menger2.** brepkit needs 0.14 ms and Heartwood 0.81 ms. The sponge has 414 faces, all of them flat. brepkit cuts each of them to one line segment, and circles to points on them. That is right here, but not where a face has holes: across the plate with 1024 holes brepkit returns an area of 19,236 instead of 1,197.
- **Reading the free-form files of C27.** brepkit needs 2 ms and Heartwood 4 ms.
- **One round hole through a box, C1.** remus needs 0.038 ms and Heartwood 0.042 ms. remus has a path of its own for this case.
- **Cuts of free-form fields, C25.** next.BREP needs 5.0 ms for two of the three cases and Heartwood 6.6 ms.
- **Small solids with flat faces: C2, C3, C14, C9 and the stacks of C26.** Manifold needs between half and 1.5 times the time of Heartwood. Most of these operations take about 0.1 ms. For the two boxes of C14/gap, which do not touch, CGAL's corefinement and the method of Cherchi are level with Heartwood or a little ahead.
- **Peak memory of small jobs.** The 1000 copies of C24/place and the assembly of C20 make the process of Heartwood grow by 0.4 and 1.8 MB, and that of OpenCASCADE by 0 and 0.35.
- **Long chains on many threads.** Manifold can wait and do all steps of C9/L3/seq at once. On 12 threads this takes 140 ms, and Heartwood needs 343 ms.

## What Heartwood gets wrong

No answer was wrong. Two cases fail and two results do not pass Heartwood's own check.

- **Stacks of boxes, C26.** `C26/grid7x4x4` and `C26/grid10` end with "the result does not close along an edge". A scan of 478 stacks of up to 20 boxes on a side, with one call that unites all boxes, found 13 that fail:

  | What Heartwood says | Stacks, in boxes along x, y and z |
  |---|---|
  | the result does not close along an edge | 7x4x4, 13x5x2, 13x5x4, 13x6x3, 13x10x2, 14x4x4, 19x7x2, 20x7x2 |
  | the cut boundary of a face does not close | 10x5x3, 10x5x5, 11x7x4 |
  | contradictory evidence about a face of the first or second body | 10x7x4, 11x6x4 |

- **A file with coordinates rounded to 5 decimals, C27.** The bracket is read, but its own check says that edge 8 is 4.8e-6 off a face. The file with 6 decimals passes.
- Fillets, chamfers and shells are being built on other branches, so 10 cases wait for them.

The suite [brep-conformance](../../bench/conformance/README.md) has 5,217 cases that others wrote, and finds more. Its README sorts every failure of Heartwood by cause.

## What the others get wrong

Table.md lists every wrong answer with its distance from the right one. These are the ones that say most about a kernel:

- **OpenCASCADE** gets every case right except C19/random, where one of 250 distances is too large. Heartwood found two points that are closer. In the random pairs it fails 3 of 500.
- **springrep** gets no case wrong, and refuses one random pair of 500. It is the most careful of the new kernels, and slow on large bodies.
- **brepkit** has almost every function, but 26 cases are wrong. Its distances between curved solids are far off, for example 5.92 instead of 3.83 for two rods, and 81 of the 500 random pairs are wrong.
- **SMLib** in its open source form returns 15795 instead of 10800 for C9/L2/multi, and its meshes enclose no volume.
- **Cherchi's method** is exact for triangles, but fails on some solids whose faces or points coincide. In C3 its volume is 13% off.
- **SolidCraft** gets no case wrong, and needs about a hundred times the time of Heartwood.

## Notes on the other kernels

- **A small cut on a large body.** C5 cuts one small hole into a plate that has 1024. Heartwood needs less than 1 ms, OpenCASCADE 224 ms, brepkit 317 ms and Manifold 529 ms. The time of Heartwood follows the size of the change.
- **Cutting one at a time** is the worst case for most kernels. For the 100 holes of C4/N10/seq Heartwood needs 6 ms, Manifold 465, springrep 584, SMLib 826, cad-kernel 1,027, brepkit 1,141 and OpenCASCADE 1,584. With all 1024 holes of C4/N32/seq only Heartwood ends within the limit.
- **OpenCASCADE's options.** Without a history and without the check for solids that are inside out, it takes 1.4 times less time in the median. Tight boxes gain 3% in the median. They are up to twice as fast on turned free-form solids, and half as fast on the plate with 1024 holes. Gluing makes stacks of boxes 1.3 to 2.5 times faster. The table takes the best way for each case.
- **Placed copies.** OpenCASCADE keeps one shape and a position for each copy, so 1000 copies take 0.1 MB and 1.4 ms. Heartwood shares the solid as well, and needs 0.13 MB and 0.06 ms. brepkit writes each copy out, which takes 19 MB.
- **Chamfer corners.** OpenCASCADE and others put a flat triangle where three chamfers meet, which gives 22524 instead of 22542. It is a choice of design, and both count as right. next.BREP returns 22560. That is more than the three chamfers leave, and counts as wrong.
- **The tangent hole, C10.** OpenCASCADE returns one solid that is pinched along the line where the hole touches the side face, and its validity check accepts it.
- **Nearly flush faces.** At offsets of 1e-9 and 1e-7, OpenCASCADE joins the two boxes of C14. At 1e-5 and 1e-3 it keeps the gap.
- **Volumes of free-form solids.** OpenCASCADE integrates to the accuracy that it is asked for. The time in C16 is that of its default. To judge a result, the runner asks for 1e-10.
- **Edges without a length.** The rounded block has 48 real edges. OpenCASCADE reports 56, because each of the 8 spherical corners has an edge of zero length.

## Linux

All rivals were also built and run on clean machines of GitHub with Ubuntu, where Heartwood gets the same cases right. Those machines are no good for exact times, but Heartwood ran on each of them as well, so its factor to a rival says something. Everything is two to three times faster there than on the busy PC, and small operations gain most.

- Manifold is ahead of Heartwood on eight of the twelve cases of C14, on most of them by less than a quarter. For C14/step/1e-7 Heartwood needs 2.6 times as long.
- CGAL's corefinement is ahead or level on the four cases of C14/gap, by a quarter at most. The method of Cherchi is close behind Heartwood there.
- remus needs 0.018 ms for C1, and Heartwood 0.020 ms. The four holes of C4/N4/multi, which do not take its path for a single hole, need 21 ms.
- GCC breaks the method of Cherchi, which then crashes on most cases. So it is built with clang on Linux.

So the final run should happen on both systems.

## The random pairs

Each of the 500 pairs of C18 is united, intersected and cut. The volumes have to agree with each other and with a reference that uses no kernel.

| Kernel | Wrong | Refused | Median in ms | Slowest 1% from, in ms |
|---|---:|---:|---:|---:|
| Heartwood | 0 | 0 | 0.12 | 0.82 |
| springrep | 0 | 1 | 2.2 | 83 |
| OpenCASCADE | 3 | 0 | 14 | 214 |
| brepkit | 81 | 5 | 3.8 | 153 |
| Manifold | 0 | 1 | 8.1 | 308 |
| SolidCraft, on 100 pairs | 0 | 1 | 27 | 223 |

These pairs defeat OpenCASCADE. They are tests of Heartwood now:

| Pair | Solids | What OpenCASCADE returned |
|---:|---|---|
| 109 | Lattice: cylinder r 1, torus R 3 r 1, touching from outside | The union has a volume of -46.65 instead of 71.78. The torus is inside out. The validity check rejects it. |
| 198 | Generic: cylinder, torus | See below. |
| 308 | Generic: sphere, torus | All three volumes are right, but the validity check rejects all three results. |
| 457 | Lattice: tori R 5 r 1 and R 4 r 1 in the same plane | The intersection is empty instead of 37.36, and the union is 100.06 instead of 140.29. The validity check passes both. |

Pair 198 depends on the last digits of the numbers. An earlier runner made both solids at the origin and moved them with a matrix. Then OpenCASCADE returned an empty intersection instead of 29.52, which is 91% of the torus, and the validity check passed it. The runner of today makes the solids where they stand, which changes their place by rounding only, and the same pair comes out right. The union alone looks nearly right in the bad case too (187.94 against 188.02), so only the reference gives the failure away.
