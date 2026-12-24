# Competitor baselines

Measured on 24 December 2026 on a laptop with a Core Ultra 7 155U (14 threads, 32 GB) running Windows 11. The cases are described in [bench/baselines/cases.md](../../bench/baselines/cases.md). [bench/baselines/README.md](../../bench/baselines/README.md) says how to run them again. Raw results are in `bench/baselines/results/`.

[Note 09](09-theory-tolerances.md) explains why a wrong solid can pass a validity check and agree with every volume, and [note 15](15-theory-structures.md) what the time of a small change can be at best.

| Kernel | Version | Kind |
|---|---|---|
| OCCT | 8.0, from the `cadquery-ocp` 8.0.1.1.0 wheel | B-rep |
| Manifold | 4.0.0, from the `manifold3d` wheel | Triangle mesh |
| SolidCore | commit `4b2a82a`, `solidcore` 1.0.1 | B-rep, Rust |

## What the numbers say

- **OCCT gets slow as a body grows.** Cutting one small hole takes 2.8 ms in a plain box (C1) and 661 ms in a plate that already has 1024 holes (C5). A small edit costs about 240 times more on the large body.
- **Cutting one at a time is the worst case for OCCT.** Drilling the 1024 holes one by one took 412 s. One operation with all 1024 tools took 4.4 s, or 2.2 s in parallel mode.
- **Parallel mode helps large and curved cases only.** It is 1.5 to 2.7 times faster on the multi-tool plates and on the free-form cuts. On cases under about 5 ms it makes little difference or is slower.
- **OCCT is accurate and hard to break.** Every C1 to C14 result passed its validity check, and every volume with a closed form matched except the chamfer, which is explained below. It failed 4 of the 500 random pairs. All 4 involve a torus, and 185 of the 500 pairs do.
- **Two of those 4 failures are silent.** OCCT returned a wrong solid, reported no error, and its validity check passed it.
- **SolidCore was not measured.** Its kernel crate, `solidcore-kernel`, has 1.29 million lines and did not finish an optimised build. The first try ran for 30 minutes, about 5 of them paused so that OCCT could be timed. The second ran for 12 minutes next to other builds. The compiler held up to 7.3 GB of memory. The runner in `bench/baselines/solidcore/` passes the type checker but has never run, so expect to fix things in it.

## Booleans, fillets and shells

Median time in milliseconds. Face, edge and vertex counts are those of the OCCT result, and include seam edges. Manifold works on triangles with 128 segments to a circle, so its times are for a different job: it finds no exact curves, and its volumes on round parts are off by 0.01% to 0.14%.

| Case | OCCT serial | OCCT parallel | OCCT faces / edges / vertices | SolidCore | Manifold (mesh) |
|---|---:|---:|---|---:|---:|
| C1 | 2.76 | 2.97 | 7 / 15 / 10 | not run | 4.55 |
| C2 | 4.62 | 4.84 | 12 / 30 / 20 | not run | 0.42 |
| C3 | 2.30 | 2.90 | 12 / 26 / 16 | not run | 0.48 |
| C3/unify | 0.94 | not run | 10 / 24 / 16 | not run | not run |
| C4/N4/seq | 87.7 | 87.8 | 22 / 60 / 40 | not run | 309 |
| C4/N4/multi | 50.4 | 18.8 | 22 / 60 / 40 | not run | 71.5 |
| C4/N10/seq | 2,329 | 1,892 | 106 / 312 / 208 | not run | 6,094 |
| C4/N10/multi | 334 | 146 | 106 / 312 / 208 | not run | 184 |
| C4/N32/seq | 411,826 | not run | 1030 / 3084 / 2056 | not run | not run |
| C4/N32/multi | 4,369 | 2,206 | 1030 / 3084 / 2056 | not run | 3,366 |
| C5 | 661 | 685 | 1031 / 3087 / 2058 | not run | 428 |
| C6/common | 16.6 | 11.1 | 4 / 6 / 4 | not run | 4.00 |
| C6/fuse | 14.9 | 8.95 | 8 / 14 / 8 | not run | 6.83 |
| C7 | 42.8 | 30.3 | 7 / 11 / 7 | not run | 4.01 |
| C8/sphere-box | 4.61 | 4.06 | 4 / 9 / 5 | not run | 9.39 |
| C8/sphere+sphere | 13.1 | 7.58 | 2 / 9 / 6 | not run | 14.3 |
| C8/cone-cylinder | 55.8 | 36.4 | 4 / 8 / 5 | not run | 3.53 |
| C8/torus-box | 2.88 | 3.58 | 3 / 3 / 2 | not run | 25.0 |
| C8/torus*cylinder | 49.0 | 28.4 | 5 / 7 / 4 | not run | 8.98 |
| C9/L1/seq | 27.2 | 22.2 | 30 / 72 / 40 | not run | 1.15 |
| C9/L1/multi | 21.1 | 15.0 | 30 / 72 / 40 | not run | 1.45 |
| C9/L1/multi/unify | 1.54 | not run | 30 / 72 / 40 | not run | not run |
| C9/L2/seq | 1,096 | 950 | 414 / 984 / 488 | not run | 70.8 |
| C9/L2/multi | 558 | 414 | 414 / 984 / 488 | not run | 22.8 |
| C9/L2/multi/unify | 25.6 | not run | 414 / 984 / 488 | not run | not run |
| C9/L3/seq | 227,178 | not run | 7326 / 16920 / 7912 | not run | 3,136 |
| C9/L3/multi | 65,491 | 25,326 | 7326 / 16920 / 7912 | not run | 394 |
| C9/L3/multi/unify | 1,253 | not run | 7326 / 16920 / 7912 | not run | not run |
| C10/tangent-hole | 5.31 | 4.57 | 9 / 20 / 12 | not run | 3.03 |
| C10/tangent-boss | 4.73 | 3.75 | 8 / 17 / 11 | not run | 2.22 |
| C10/cyl+cyl-tangent | 8.66 | 4.14 | 7 / 8 / 4 | not run | 2.63 |
| C10/cyl-cyl-inner-tangent | 5.58 | 4.37 | 4 / 5 / 2 | not run | 4.45 |
| C10/coincident-wall | 6.56 | 4.63 | 9 / 19 / 12 | not run | 6.94 |
| C10/coincident-wall/unify | 0.76 | not run | 7 / 15 / 10 | not run | not run |
| C10/same-hole-again | 3.47 | 3.20 | 7 / 15 / 10 | not run | 2.41 |
| C11/fillet-box12 | 15.6 | not run | 26 / 56 / 24 | not run | not run |
| C11/bracket-fillet1 | 17.9 | not run | 10 / 24 / 16 | not run | not run |
| C11/bracket-fillet2 | 30.7 | not run | 18 / 40 / 24 | not run | not run |
| C11/chamfer-box12 | 14.3 (wrong volume) | not run | 26 / 48 / 24 | not run | not run |
| C12 | 6.10 | not run | 11 / 24 / 16 | not run | not run |
| C13/slab-box | 51.2 | 23.2 | 11 / 24 / 16 | not run | not run |
| C13/slab-slab | 224 | 102 | 9 / 19 / 13 | not run | not run |
| C13/slab+slab | 225 | 150 | 12 / 31 / 21 | not run | not run |
| C14/gap/1e-09 | 4.41 | 4.11 | 11 / 24 / 16 | not run | 0.41 |
| C14/overlap/1e-09 | 2.87 | 3.67 | 11 / 24 / 16 | not run | 0.39 |
| C14/step/1e-09 | 5.87 | 5.39 | 14 / 28 / 16 | not run | 0.41 |
| C14/gap/1e-07 | 3.82 | 3.60 | 11 / 24 / 16 | not run | 0.35 |
| C14/overlap/1e-07 | 3.80 | 3.75 | 11 / 24 / 16 | not run | 0.40 |
| C14/step/1e-07 | 5.74 | 5.90 | 14 / 28 / 16 | not run | 0.46 |
| C14/gap/1e-05 | 1.68 | 2.04 | 12 / 24 / 16 | not run | 0.08 |
| C14/overlap/1e-05 | 4.81 | 4.98 | 11 / 24 / 16 | not run | 0.38 |
| C14/step/1e-05 | 4.96 | 5.33 | 14 / 30 / 18 | not run | 0.60 |
| C14/gap/1e-03 | 1.38 | 2.10 | 12 / 24 / 16 | not run | 0.08 |
| C14/overlap/1e-03 | 5.14 | 4.96 | 11 / 24 / 16 | not run | 0.42 |
| C14/step/1e-03 | 6.14 | 6.23 | 14 / 30 / 18 | not run | 0.55 |

"Not run" means nobody tried that combination. Manifold has no fillet, chamfer or shell operation, and C13 was not converted to a mesh. OCCT was run in parallel mode for every boolean except C4/N32/seq and C9/L3/seq, which take minutes. Fillets, the shell and `unify` have no parallel switch in these scripts.

## Tessellation, mass properties, queries and STEP on OCCT

| Case | Work | Time |
|---|---|---:|
| C15 | Mesh the rounded block at 0.01, 3492 triangles | 21.3 ms serial, 7.3 ms parallel |
| C15 | Mesh the filleted bracket at 0.01, 2150 triangles | 13.4 ms serial, 7.7 ms parallel |
| C16 | Volume of the 32 x 32 plate, default integration | 137 ms |
| C16 | Volume of the 32 x 32 plate, adaptive to 1e-6 | 1248 ms |
| C16 | Volume of the filleted bracket, default and adaptive | 1.9 ms and 6.0 ms |
| C16 | Point in solid, 10 x 10 plate, 106 faces | 397 µs per point |
| C16 | Point in solid, filleted bracket, 18 faces | 72 µs per point |
| C16 | Ray against all faces, 10 x 10 plate | 198 µs per ray |
| C16 | Ray against all faces, filleted bracket | 29 µs per ray |
| C17 | Write the 32 x 32 plate to STEP, 4.07 MB | 3.4 s |
| C17 | Read it back | 8.4 s |

The point query on the plate ran 87000 points instead of 100000, to stay within its 40 s limit. The other three ran all 100000. These times include one Python call per query, which was not measured on its own. On the 10 x 10 plate an exact count puts 54187 of the 100000 points inside. An earlier full OCCT run also gave 54187. Manifold gave 54190 on its polygonal holes, in 46 ms for all 100000 points.

The STEP round trip kept the volume, all 1030 faces and the validity.

## C18 random pairs

| Kernel | Generic pairs failed | Lattice pairs failed | Median, generic | Median, lattice |
|---|---:|---:|---:|---:|
| OCCT | 2 of 250 (0.8%) | 2 of 250 (0.8%) | 32.2 ms | 6.6 ms |
| Manifold | 0 of 250 | 0 of 250 | 13.9 ms | 3.9 ms |
| SolidCore | not run | not run | | |

The medians cover all three operations and include the 173 pairs that do not overlap. For OCCT, the generic pairs that do overlap have a median of 42.5 ms, a 95th percentile of 135 ms and a maximum of 368 ms. The lattice pairs that overlap have a median of 39.9 ms, a 95th percentile of 185 ms and a maximum of 840 ms.

The four OCCT failures give the same result in serial and parallel mode:

| Pair | Seed | Solids | What OCCT returned |
|---:|---|---|---|
| 109 | 5207640365981978545 | Lattice: cylinder r 1, torus R 3 r 1, touching from outside | The union has a volume of -46.65 instead of 71.78. The torus is inside out. The validity check rejects it. |
| 198 | 5207640365981978634 | Generic: cylinder, torus | The intersection is empty. It should be 29.52, which is 91% of the torus. The validity check passes it. |
| 308 | 5207640365981978744 | Generic: sphere, torus | All three volumes are right, but the validity check rejects all three results. |
| 457 | 5207640365981978893 | Lattice: tori R 5 r 1 and R 4 r 1 in the same plane | The intersection is empty instead of 37.36, and the union is 100.06 instead of 140.29. The validity check passes both. |

Pair 198 shows why C18 compares with an outside reference. The union alone looks nearly right there (187.94 against 188.02), and only the intersection gives the failure away.

## Distances, clashes and sections on OCCT

These cases ran on 24 December 2026, while other programs used about eight cores. That makes the wall-clock times much longer than the processor times. The table gives the processor time of one thread per call, from [cpu.py](../../bench/baselines/cpu.py). `results/occt.json` has the wall-clock times.

| Case | Work | Processor time, ms |
|---|---|---:|
| C19/boxes | Distance of two boxes, one of them turned | 5.3 |
| C19/rods | Distance of two cylinders | 14 |
| C19/rings | Distance of two tori | 33 |
| C19/cone-ring | Distance of a cone and a torus | 20 |
| C19/plate10-pin | Distance of a pin to its hole, in a plate with 100 holes | 27 |
| C19/plate10-plate10 | Distance of two plates with 100 holes each | 3,875 |
| C19/slab-ball | Distance of a free-form slab and a sphere | 10 |
| C19/slab-ring | Distance of a free-form slab and a torus | 11 |
| C19/slab-slab | Distance of two free-form slabs | 127 |
| C19/random | Distances of all 250 random pairs | 2,047 |
| C21/block-hole | Section of a block with a hole | 4.4 |
| C21/torus | Section of a torus by a tilted plane | 87 |
| C21/plate32 | Section of a plate through 1024 holes | 922 |
| C21/plate32-across | Section across the same plate | 344 |
| C21/menger2 | Section of a sponge with 414 faces | 127 |
| C21/slab | Section of a free-form slab | 174 |
| C22/block-hole | Split of a block with a hole | 13 |
| C22/torus | Split of a torus | 74 |
| C22/plate32 | Split of a plate through 1024 holes | 2,125 |
| C22/plate32-across | Split across the same plate | 1,258 |
| C22/menger2 | Split of a sponge | 277 |
| C22/slab | Split of a free-form slab | 109 |

- All splits are valid and keep the volume.
- In one of the 250 random pairs, the distance from OCCT is more than 1e-6 too large. Heartwood found two points that are closer.
- The assembly of case C20 has 1000 parts and 864 pairs to test. One call per pair took 2.1 s in a first run and 4.7 s in a second one, both wall-clock times.

## Other behaviour to know about

- **Chamfer corners.** OCCT cuts all 12 edges of the box at a setback of 3 and adds a flat triangle at each corner. The three chamfer planes already meet in one point without it. The result has 26 faces and a volume of 22524, where the plain chamfer has 18 faces and 22542. It is a different design choice and the solid is valid.
- **Tangent hole (C10).** OCCT returns one solid that is pinched along the line where the hole touches the side face, and its validity check accepts it. Heartwood needs a rule for this case: return the pinched body or refuse it.
- **Nearly flush faces (C14).** At offsets of 1e-9 and 1e-7, OCCT joins the two boxes. The volume is off by at most 4.2e-6 mm³. At 1e-5 and 1e-3 it keeps the gap, returns two solids, and the volumes are exact to rounding. No case gave a sliver or an invalid solid.
- **Volume integration.** On the united free-form slabs, OCCT's adaptive volume at a relative setting of 1e-6 is off by 3.9e-7. At 1e-8 it comes within 1e-9 of the exact value, so the shape is right and the integrator caused the error. With a setting of 1e-4, the volume of one plain slab came out as 31999.788 instead of 32000.
- **Degenerate edges.** The rounded block has 48 real edges. OCCT reports 56, because each of the 8 spherical corners has an edge of zero length.

## How far to trust the timings

- Other programs, including other builds in this project, ran during the measurements. Each row's `other_cores` says how many cores they used. The usual figure is 2 to 6. Five rows are the most affected: C4/N32/seq (5.8 cores), C9/L3/seq (3.6), C9/L3/multi (8.6 serial, 5.3 parallel) and C9/L3/multi/unify (6.0). The first four are single runs. C5 costs 661 ms per cut at the full size, which suggests about 340 s for C4/N32/seq on a quieter machine.
- An earlier pass with 6 to 10 cores busy gave times up to about 3.7 times higher, and was thrown away. Compare `ms_min` as well as the median, and run the kernels you compare one after the other.
- C18 rows do not record the load.
- The laptop has fast and slow cores, and Windows chooses between them. No run was pinned to a core.
- OCCT keeps its default settings: history on, no fuzzy tolerance, no oriented boxes.

## Targets for Heartwood

- C5 is the case to win by the widest margin. Its cost should depend on the faces the new hole touches and not on the 1030 faces of the plate.
- C16 point queries on the plate cost OCCT 397 µs. Manifold needs 0.46 µs per point on the mesh of the same plate, when given all the points at once.
- The torus pairs in C18 are where OCCT is weakest. Pairs 109, 198, 308 and 457 should be regression tests.
