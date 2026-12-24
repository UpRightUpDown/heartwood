# Heartwood and the others

**Some of these numbers come from quick runs on a busy machine. They only show where to look.**

Windows 11, 12 threads. During 1927 of 2379 timings other programs kept more than one core busy.

## The goal, case by case

A case counts when Heartwood and at least one other kernel get it right. The closest of the others decides.

| Measure | Cases | At least 1.5 times ahead | Ahead by less | Behind |
|---|---:|---:|---:|---:|
| Processor time on one thread, least of the runs | 111 | 96 | 7 | 8 |
| Time on the wall with as many threads as the kernel likes, least of the runs | 111 | 100 | 8 | 3 |
| Memory by which the process grows at its peak, on one thread | 87 | 80 | 3 | 4 |
| Memory that a result adds while the solids that it came from are still there | 74 | 20 | 9 | 45 |

## Where Heartwood needs more than two thirds of another kernel

### Processor time on one thread, least of the runs

| Case | Heartwood in ms | The others, with ms in brackets |
|---|---:|---|
| C21/menger2 | 0.78 | brepkit 4.12.12 0.18× (0.14) |
| C27/read/wavy-6 | 4.01 | brepkit 4.12.12 0.49× (1.95) |
| C27/read/wavy-5 | 3.88 | brepkit 4.12.12 0.59× (2.31) |
| C14/step/1e-7 | 0.19 | Manifold 4.0.0 0.70× (0.13) |
| C14/step/1e-9 | 0.16 | Manifold 4.0.0 0.82× (0.13) |
| C14/step/1e-3 | 0.19 | Manifold 4.0.0 0.88× (0.17) |
| C14/overlap/1e-3 | 0.12 | Manifold 4.0.0 0.94× (0.11) |
| C14/gap/1e-7 | 0.084 | CGAL 6.2.1 corefinement 0.96× (0.081), Manifold 4.0.0 1.28× (0.11) |
| C14/overlap/1e-5 | 0.11 | Manifold 4.0.0 1.02× (0.11) |
| C14/gap/1e-3 | 0.071 | CGAL 6.2.1 corefinement 1.14× (0.081), Manifold 4.0.0 1.40× (0.099) |
| C14/gap/1e-5 | 0.061 | Manifold 4.0.0 1.20× (0.073), CGAL 6.2.1 corefinement 1.32× (0.081) |
| C14/overlap/1e-7 | 0.079 | Manifold 4.0.0 1.34× (0.11) |
| C14/gap/1e-9 | 0.060 | CGAL 6.2.1 corefinement 1.38× (0.083) |
| C14/step/1e-5 | 0.16 | Manifold 4.0.0 1.39× (0.22) |
| C3 | 0.071 | Manifold 4.0.0 1.44× (0.10) |

### Time on the wall with as many threads as the kernel likes, least of the runs

| Case | Heartwood in ms | The others, with ms in brackets |
|---|---:|---|
| C21/menger2 | 0.73 | brepkit 4.12.12 0.21× (0.15) |
| C27/read/wavy-6 | 3.83 | brepkit 4.12.12 0.65× (2.48) |
| C14/step/1e-7 | 0.18 | Manifold 4.0.0 0.80× (0.14) |
| C14/step/1e-3 | 0.15 | Manifold 4.0.0 1.15× (0.18) |
| C27/read/wavy-5 | 3.83 | brepkit 4.12.12 1.15× (4.41) |
| C14/step/1e-9 | 0.12 | Manifold 4.0.0 1.18× (0.14) |
| C14/gap/1e-7 | 0.073 | CGAL 6.2.1 corefinement 1.29× (0.094) |
| C14/gap/1e-9 | 0.066 | CGAL 6.2.1 corefinement 1.44× (0.094) |
| C3 | 0.077 | Manifold 4.0.0 1.47× (0.11) |
| C14/overlap/1e-7 | 0.078 | Manifold 4.0.0 1.49× (0.12) |
| C14/overlap/1e-5 | 0.080 | Manifold 4.0.0 1.50× (0.12) |

### Memory by which the process grows at its peak, on one thread

| Case | Heartwood in MB | The others, with MB in brackets |
|---|---:|---|
| C16/rays/ring | 11.6 | brepkit 4.12.12 0.00× (0.000) |
| C16/rays/plate10 | 19.1 | brepkit 4.12.12 0.01× (0.20) |
| C16/points/ring | 3.83 | brepkit 4.12.12 0.02× (0.074) |
| C16/points/plate10 | 3.78 | brepkit 4.12.12 0.07× (0.27) |
| C9/L2/seq | 2.42 | anvil-brep 0.2.0 1.06× (2.58) |
| C15/ball | 1.10 | anvil-brep 0.2.0 1.19× (1.31) |
| C27/read/wavy-6 | 0.45 | brepkit 4.12.12 1.44× (0.66) |

### Memory that a result adds while the solids that it came from are still there

| Case | Heartwood in kB | The others, with kB in brackets |
|---|---:|---|
| C10/cyl+cyl-tangent | 4.66 | arris 0.15.0 0.03× (0.15), anvil-brep 0.2.0 0.85× (3.94), cad-kernel 0.42.1 1.47× (6.82) |
| C14/gap/1e-5 | 6.02 | arris 0.15.0 0.04× (0.22), truck (32d7780) 1.33× (7.98) |
| C2 | 17.4 | Cherchi et al. (7bd6c26) 0.06× (0.97), arris 0.15.0 0.40× (7.03), anvil-brep 0.2.0 0.54× (9.34), truck (32d7780) 0.74× (12.9), brepkit 4.12.12 0.75× (13.1), cad-kernel 0.42.1 0.98× (17.0) |
| C8/sphere+sphere | 5.00 | brepkit 4.12.12 0.15× (0.77), anvil-brep 0.2.0 0.48× (2.42), cad-kernel 0.42.1 1.20× (6.02) |
| C8/torus-box | 6.54 | brepkit 4.12.12 0.18× (1.18), arris 0.15.0 0.23× (1.50), anvil-brep 0.2.0 0.37× (2.43), cad-kernel 0.42.1 0.45× (2.94) |
| C10/tangent-boss | 8.43 | arris 0.15.0 0.18× (1.54), brepkit 4.12.12 0.79× (6.63), anvil-brep 0.2.0 0.85× (7.15), cad-kernel 0.42.1 1.36× (11.5) |
| C8/sphere-box | 8.03 | arris 0.15.0 0.19× (1.50), anvil-brep 0.2.0 0.40× (3.25), cad-kernel 0.42.1 0.77× (6.21), brepkit 4.12.12 0.77× (6.22) |
| C1 | 4.47 | arris 0.15.0 0.30× (1.36), anvil-brep 0.2.0 1.09× (4.86), brepkit 4.12.12 1.47× (6.57) |
| C8/torus*cylinder | 35.2 | brepkit 4.12.12 0.31× (10.8), arris 0.15.0 0.63× (22.3) |
| C6/common | 10.3 | brepkit 4.12.12 0.32× (3.29), anvil-brep 0.2.0 0.44× (4.53), cad-kernel 0.42.1 0.79× (8.16), arris 0.15.0 1.00× (10.4), springrep 2.6.1 1.42× (14.7) |
| C22/block-hole | 22.6 | arris 0.15.0 0.35× (7.99), brepkit 4.12.12 0.91× (20.5) |
| C17/import | 3,675 | brepkit 4.12.12 0.36× (1,331) |
| C27/cut/bracket-6 | 4.62 | arris 0.15.0 0.38× (1.75) |
| C27/cut/bracket-5 | 4.62 | arris 0.15.0 0.38× (1.75) |
| C14/gap/1e-3 | 6.02 | arris 0.15.0 0.38× (2.30), truck (32d7780) 1.33× (7.98), anvil-brep 0.2.0 1.47× (8.86) |
| C9/L2/seq | 682 | anvil-brep 0.2.0 0.41× (280), cad-kernel 0.42.1 0.76× (522), arris 0.15.0 1.42× (969) |
| C6/fuse | 10.8 | anvil-brep 0.2.0 0.44× (4.82), brepkit 4.12.12 0.61× (6.57), cad-kernel 0.42.1 0.81× (8.81), arris 0.15.0 0.98× (10.6) |
| C27/read/bracket-6 | 23.0 | cad-kernel 0.42.1 0.44× (10.2), brepkit 4.12.12 0.54× (12.5), arris 0.15.0 0.94× (21.6) |
| C27/read/bracket-5 | 20.2 | cad-kernel 0.42.1 0.51× (10.2), brepkit 4.12.12 0.60× (12.1), arris 0.15.0 1.02× (20.7) |
| C10/cyl-cyl-inner-tangent | 7.26 | cad-kernel 0.42.1 0.52× (3.78) |
| C27/read/wavy-5 | 105 | brepkit 4.12.12 0.54× (57.1), cad-kernel 0.42.1 0.77× (80.4), springrep 2.6.1 1.33× (139) |
| C27/read/wavy-6 | 105 | brepkit 4.12.12 0.56× (59.0), cad-kernel 0.42.1 0.77× (80.4), springrep 2.6.1 1.32× (139) |
| C10/coincident-wall | 3.43 | arris 0.15.0 0.58× (1.98) |
| C4/N4/seq | 33.0 | anvil-brep 0.2.0 0.58× (19.2), cad-kernel 0.42.1 1.03× (33.9) |
| C9/L1/seq | 45.7 | anvil-brep 0.2.0 0.61× (28.0), cad-kernel 0.42.1 1.00× (45.8), arris 0.15.0 1.04× (47.3), brepkit 4.12.12 1.23× (56.4) |
| C14/overlap/1e-3 | 10.2 | arris 0.15.0 0.63× (6.41), anvil-brep 0.2.0 0.87× (8.89), brepkit 4.12.12 1.20× (12.2), truck (32d7780) 1.31× (13.4), cad-kernel 0.42.1 1.48× (15.1) |
| C14/overlap/1e-5 | 10.2 | arris 0.15.0 0.63× (6.41), anvil-brep 0.2.0 0.87× (8.89), truck (32d7780) 1.23× (12.5), brepkit 4.12.12 1.32× (13.5), cad-kernel 0.42.1 1.47× (15.1) |
| C3 | 8.38 | arris 0.15.0 0.63× (5.26), anvil-brep 0.2.0 1.06× (8.90) |
| C4/N4/multi | 33.0 | brepkit 4.12.12 0.64× (21.3), cad-kernel 0.42.1 1.06× (35.0), arris 0.15.0 1.11× (36.5) |
| C9/L2/multi | 674 | cad-kernel 0.42.1 0.71× (482), arris 0.15.0 0.93× (624), brepkit 4.12.12 1.35× (907) |
| C26/wall6 | 36.1 | brepkit 4.12.12 0.73× (26.4) |
| C22/plate32-across | 544 | brepkit 4.12.12 0.74× (405) |
| C7 | 22.9 | brepkit 4.12.12 0.74× (17.0), arris 0.15.0 0.75× (17.2) |
| C15/ball | 202 | anvil-brep 0.2.0 0.75× (152), arris 0.15.0 1.03× (208) |
| C9/L1/multi | 45.7 | cad-kernel 0.42.1 0.76× (34.9), arris 0.15.0 0.86× (39.3), brepkit 4.12.12 1.04× (47.4) |
| C15/ring | 292 | arris 0.15.0 0.79× (231), springrep 2.6.1 1.08× (315), anvil-brep 0.2.0 1.09× (318), cad-kernel 0.42.1 1.12× (328) |
| C14/gap/1e-9 | 6.54 | arris 0.15.0 0.81× (5.32), truck (32d7780) 1.22× (7.98), anvil-brep 0.2.0 1.36× (8.89) |
| C10/tangent-hole | 9.86 | brepkit 4.12.12 0.82× (8.14), cad-kernel 0.42.1 1.31× (12.9) |
| C4/N10/multi | 197 | brepkit 4.12.12 0.87× (172) |
| C14/overlap/1e-7 | 6.54 | arris 0.15.0 0.90× (5.87), brepkit 4.12.12 1.35× (8.81), anvil-brep 0.2.0 1.36× (8.89) |
| C14/overlap/1e-9 | 6.54 | arris 0.15.0 0.90× (5.87), anvil-brep 0.2.0 1.36× (8.89) |
| C4/N32/multi | 1,990 | brepkit 4.12.12 0.94× (1,868) |
| C22/menger2 | 489 | arris 0.15.0 0.96× (467) |
| C4/N10/seq | 196 | cad-kernel 0.42.1 0.98× (192) |
| C14/step/1e-9 | 6.44 | arris 0.15.0 1.00× (6.42), anvil-brep 0.2.0 1.38× (8.86), brepkit 4.12.12 1.46× (9.38) |
| C15/plate32 | 3,883 | brepkit 4.12.12 1.00× (3,883) |
| C14/step/1e-3 | 8.96 | anvil-brep 0.2.0 1.04× (9.30), brepkit 4.12.12 1.13× (10.1), arris 0.15.0 1.28× (11.5) |
| C14/gap/1e-7 | 6.55 | brepkit 4.12.12 1.21× (7.93), truck (32d7780) 1.22× (7.98), anvil-brep 0.2.0 1.36× (8.89) |
| C8/cone-cylinder | 12.0 | brepkit 4.12.12 1.23× (14.8) |
| C23/H100/build | 291 | cad-kernel 0.42.1 1.24× (360) |
| C14/step/1e-5 | 8.96 | arris 0.15.0 1.28× (11.5) |
| C23/H100/change | 281 | cad-kernel 0.42.1 1.28× (360) |
| C14/step/1e-7 | 6.43 | anvil-brep 0.2.0 1.38× (8.86) |
| C23/H50/build | 146 | cad-kernel 0.42.1 1.44× (212) |

## How many cases each kernel gets right

Any way of running it counts. `invalid` are right volumes that the kernel's own check turns down.

| Kernel | Licence | Right | Wrong | Failed | Too slow | No function | Invalid |
|---|---|---:|---:|---:|---:|---:|---:|
| Heartwood | MIT OR Apache-2.0 | 114 | 0 | 2 | 0 | 10 | 2 |
| OpenCASCADE 8.0.1 | LGPL-2.1 with exception | 116 | 1 | 0 | 4 | 0 | 1 |
| Manifold 4.0.0 | Apache-2.0 | 48 | 2 | 0 | 4 | 20 | 0 |
| springrep 2.6.1 | MIT OR Apache-2.0 | 91 | 0 | 0 | 18 | 15 | 0 |
| arris 0.15.0 | MIT OR Apache-2.0 | 60 | 0 | 4 | 16 | 18 | 0 |
| cad-kernel 0.42.1 | MIT OR Apache-2.0 | 59 | 0 | 3 | 0 | 36 | 2 |
| anvil-brep 0.2.0 | MIT OR Apache-2.0 | 34 | 1 | 5 | 5 | 53 | 0 |
| SMLib (smlib-rs) | Apache-2.0 | 47 | 5 | 0 | 3 | 43 | 3 |
| keel 0.1 (f8b68bb) | GPL-3.0-or-later | 21 | 1 | 15 | 5 | 44 | 0 |
| brepkit 4.12.12 | AGPL-3.0 | 92 | 25 | 1 | 7 | 1 | 6 |
| truck (32d7780) | Apache-2.0 | 7 | 0 | 31 | 1 | 59 | 0 |
| CGAL 6.2.1 corefinement | GPL-3.0-or-later | 28 | 0 | 2 | 7 | 61 | 0 |
| CGAL 6.2.1 Nef polyhedra | GPL-3.0-or-later | 35 | 0 | 0 | 17 | 46 | 0 |
| geogram 1.10.2 | BSD-3-Clause | 34 | 0 | 0 | 4 | 41 | 0 |
| Cherchi et al. (7bd6c26) | MIT | 10 | 2 | 33 | 2 | 51 | 0 |
| SISL 4.7 (3eab298) | AGPL-3.0 | 2 | 0 | 0 | 0 | 96 | 0 |

The wrong answers, with how far the volume is off:

- OpenCASCADE 8.0.1: C19/random (6e-05)
- Manifold 4.0.0: C16/points/ring (24,826 instead of 24,839), C16/rays/ring (59,376 instead of 59,389)
- anvil-brep 0.2.0: C11/fillet-box12 (6e-04)
- SMLib (smlib-rs): C9/L2/multi (5e-01), C15/ball (1e+00), C15/ring (1e+00), C15/rounded-block (1e+00), C15/bracket (1e+00)
- keel 0.1 (f8b68bb): C8/torus*cylinder (8e-01)
- brepkit 4.12.12: C10/cyl-cyl-inner-tangent (2e-03), C13/slab-slab (1e-04), C13/slab+slab (6e-05), C13/slab*slab (5e-02), C19/rods (5e-01), C19/rods/again (5e-01), C19/rings (3e+00), C19/rings/again (3e+00), C19/cone-ring (1e-01), C19/cone-ring/again (1e-01), C19/slab-ball (4e-01), C19/slab-ball/again (4e-01), C19/slab-ring (6e-01), C19/slab-ring/again (6e-01), C19/slab-slab (8e-01), C19/slab-slab/again (8e-01), C19/plate10-pin (8e-02), C19/plate10-pin/again (8e-02), C19/random (1e-01), C21/plate32 (6e-04), C25/field-field (2e-05), C28/crossing (1e-01), C28/roof (3e-01), C21/block-hole (9e-05), C21/torus (5e-04)
- Cherchi et al. (7bd6c26): C3 (1e-01), C8/sphere+sphere (6e-01)

## What Heartwood gets wrong or cannot do

- C11/fillet-box12, C11/bracket-fillet1, C11/bracket-fillet2, C11/chamfer-box12, C12, C15/rounded-block, C15/bracket, C16/mass/bracket, C16/points/bracket, C16/rays/bracket: no function for it yet
- C26/grid7x4x4, C26/grid10: the result does not close along an edge
- C27/read/bracket-5, C27/cut/bracket-5: its own check says: edge 8 is 4.8e-6 off face 1

## The random pairs of C18

| Kernel | Wrong | Refused | Median ms | Slowest 1% from | Slowest |
|---|---:|---:|---:|---:|---:|
| Heartwood | 0 (0.0%) | 0 (0.0%) | 0.145 | 0.914 | 7.570 |
| springrep 2.6.1 | 0 (0.0%) | 1 (0.2%) | 2.191 | 82.590 | 138.260 |
| brepkit 4.12.12 | 81 (16.2%) | 5 (1.0%) | 3.804 | 152.706 | 346.422 |

## Large cases on more threads

Time on the wall in ms, best way of running each kernel.

| Case | Kernel | 1 | 2 | 4 | all |
|---|---|---:|---:|---:|---:|
| C4/N32/seq | Heartwood | 617 | 158 | 190 | 158 |
| C4/N32/multi | Heartwood | 21.4 | 35.2 | 17.8 | 71.2 |
| C4/N32/multi | OpenCASCADE 8.0.1 | 1,638 | 3,406 | 2,812 | 1,978 |
| C5 | Heartwood | 0.40 | 0.58 | 0.38 | 0.65 |
| C5 | OpenCASCADE 8.0.1 | 221 | 440 | 1,165 | 346 |
| C9/L3/seq | Heartwood | 1,499 | 241 | 351 | 280 |
| C9/L3/multi | Heartwood | 717 | 144 | 123 | 83.4 |
| C9/L3/multi | OpenCASCADE 8.0.1 | 20,129 | 35,566 | 17,339 | 15,306 |
| C15/plate32 | Heartwood | 6.01 | 4.53 | 3.38 | 3.35 |
| C15/plate32 | OpenCASCADE 8.0.1 | 27,409 | 27,982 | 15,673 | 8,760 |
| C16/mass/plate32 | Heartwood | 0.18 | 0.10 | 0.12 | 0.13 |
| C16/mass/plate32 | OpenCASCADE 8.0.1 | 88.6 | 152 | 88.9 | 77.5 |
| C16/points/plate10 | Heartwood | 7.48 | 3.62 | 2.51 | 1.55 |
| C16/points/plate10 | OpenCASCADE 8.0.1 | 51,557 |  | 43,509 | 34,544 |
| C16/rays/plate10 | Heartwood | 54.9 | 14.3 | 9.08 | 5.58 |
| C16/rays/plate10 | OpenCASCADE 8.0.1 | 31,944 | 33,593 | 33,193 | 14,188 |
| C16/points/ring | Heartwood | 15.8 | 9.26 | 3.61 | 2.86 |
| C16/points/ring | OpenCASCADE 8.0.1 | 3,200 | 4,399 | 4,615 | 3,199 |
| C16/rays/ring | Heartwood | 2,765 | 244 | 89.7 | 29.4 |
| C16/rays/ring | OpenCASCADE 8.0.1 | 742 | 1,325 | 1,140 | 861 |
| C16/points/bracket | OpenCASCADE 8.0.1 | 8,340 | 21,166 | 9,640 | 8,325 |
| C16/rays/bracket | OpenCASCADE 8.0.1 | 1,795 | 7,839 | 1,926 | 2,142 |
| C17/export | Heartwood | 4.67 | 4.66 | 4.13 | 4.46 |
| C17/export | OpenCASCADE 8.0.1 | 1,647 | 5,665 | 1,434 | 2,297 |
| C17/import | Heartwood | 26.3 | 15.8 | 17.6 | 14.6 |
| C17/import | OpenCASCADE 8.0.1 | 3,736 |  | 7,681 | 5,731 |
| C19/plate10-plate10 | Heartwood | 2.18 | 2.00 | 1.42 | 1.39 |
| C19/plate10-plate10 | OpenCASCADE 8.0.1 | 917 | 3,811 | 4,074 | 1,877 |
| C19/random | Heartwood | 4.94 | 4.17 | 2.99 | 2.99 |
| C20/assembly1000 | Heartwood | 4.71 | 2.54 | 1.47 | 1.09 |
| C20/assembly1000 | OpenCASCADE 8.0.1 | 748 | 1,256 | 2,633 | 899 |
| C21/plate32 | Heartwood | 6.96 | 4.31 | 5.29 | 3.88 |
| C21/plate32-across | Heartwood | 2.83 | 2.63 | 2.90 | 1.97 |
| C22/plate32 | Heartwood | 19.4 | 16.3 | 12.3 | 15.3 |
| C22/plate32 | OpenCASCADE 8.0.1 | 832 |  | 2,079 | 948 |
| C22/plate32-across | Heartwood | 6.91 | 6.30 | 6.86 | 7.12 |
| C22/plate32-across | OpenCASCADE 8.0.1 | 730 |  | 5,397 | 623 |
| C23/H200/build | Heartwood | 16.4 | 19.7 | 13.6 | 14.4 |
| C23/H200/build | OpenCASCADE 8.0.1 | 12,374 |  | 22,827 | 8,693 |
| C23/H200/change | Heartwood | 9.26 | 14.6 | 13.5 | 14.5 |
| C23/H200/change | OpenCASCADE 8.0.1 | 6,237 |  | 15,501 | 6,529 |
| C24/place | Heartwood | 0.066 | 0.059 | 0.058 | 0.066 |
| C24/place | OpenCASCADE 8.0.1 | 1.44 | 2.14 | 2.15 | 1.18 |
| C24/mass | Heartwood | 0.049 | 0.038 | 0.038 | 0.043 |
| C24/mass | OpenCASCADE 8.0.1 | 2,326 | 5,314 | 4,668 | 2.40 |
| C26/grid10 | OpenCASCADE 8.0.1 | 5,302 | 20,779 | 10,876 | 5,264 |
| C26/wall20 | Heartwood | 261 | 35.7 | 20.2 | 39.4 |
| C26/wall20 | OpenCASCADE 8.0.1 | 1,243 | 6,512 | 3,108 | 1,066 |

## Processor time on one thread, least of the runs

The first column is Heartwood in ms. The others are factors, with ms in brackets.

| Case | Heartwood | OpenCASCADE 8.0.1 | Manifold 4.0.0 | springrep 2.6.1 | arris 0.15.0 | cad-kernel 0.42.1 | anvil-brep 0.2.0 | SMLib (smlib-rs) | keel 0.1 (f8b68bb) | brepkit 4.12.12 | truck (32d7780) | CGAL 6.2.1 corefinement | CGAL 6.2.1 Nef polyhedra | geogram 1.10.2 | Cherchi et al. (7bd6c26) | SISL 4.7 (3eab298) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| C1 | 0.034 | 49× (1.66) | 51× (1.74), off by 2e-05 | 12× (0.42) | 755× (25.7) | 30× (1.01) | 118× (4.01) | 112× (3.80) | 103× (3.50) | 36× (1.24) | failed | 996× (33.9), off by 2e-05 | 389× (13.3), off by 2e-05 | 5,414× (184), off by 2e-05 | 11,530× (393), off by 2e-05 | - |
| C2 | 0.074 | 38× (2.82) | 1.6× (0.12) | 12× (0.86) | 7.7× (0.57) | 14× (1.04) | 5.6× (0.41) | 13× (0.95) | 16× (1.15) | 32× (2.34) | 5.6× (0.41) | 2.3× (0.17) | 6.9× (0.51) | 21× (1.54) | 13× (0.94) | - |
| C3 | 0.071 | 18× (1.29) | **1.4×** (0.10) | 9.4× (0.67) | 7.4× (0.53) | 14× (1.02) | 2.8× (0.20) | 17× (1.23) | 74× (5.28) | 25× (1.76) | failed | 3.4× (0.25) | 31× (2.21) | 23× (1.63) | wrong | - |
| C4/N4/seq | 0.36 | 177× (63.4) | 815× (292), off by 2e-04 | 69× (24.6) | over 20 s | 148× (52.9) | 356× (128) | 195× (70.0) | 1,618× (580) | 149× (53.5) | over 20 s | 5,914× (2,121), off by 2e-04 | over 30 s | over 20 s | over 20 s | - |
| C4/N4/multi | 0.43 | 69× (29.8) | 79× (34.2), off by 2e-04 | 8.6× (3.74) | 579× (251) | 1,431× (620) | - | 270× (117) | 1,205× (522) | 20× (8.62) | - | - | 13,185× (5,710), off by 2e-04 | 10,096× (4,372), off by 2e-04 | 8,820× (3,820), off by 2e-04 | - |
| C4/N10/seq | 3.30 | 480× (1,584) | 1,771× (5,842), off by 2e-04 | 177× (584) | over 20 s | 311× (1,027) | over 20 s | 250× (826) | over 20 s | 346× (1,141) | failed | over 30 s | over 30 s | over 20 s | over 20 s | - |
| C4/N10/multi | 1.96 | 72× (141) | 122× (239), off by 2e-04 | 23× (44.6) | over 20 s | 1,841× (3,614) | - | 570× (1,119) | over 20 s | 17× (33.5) | - | - | over 30 s | - | - | - |
| C4/N32/seq | 149 | over 60 s | over 30 s | over 25 s |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C4/N32/multi | 21.8 | 76× (1,657) | 195× (4,237), off by 2e-04 | over 25 s |  |  |  |  |  | 33× (729) |  |  |  |  |  |  |
| C5 | 0.39 | 580× (224) | 1,372× (529), off by 2e-04 | over 25 s |  |  |  |  |  | 823× (317) |  |  |  |  |  |  |
| C6/common | 0.081 | 72× (5.83) | 53× (4.35), off by 6e-04 | 24× (1.94) | 2,252× (183) | 12× (0.97) | 84× (6.83) | 259× (21.1) | failed | 66× (5.36) | failed | 2,283× (186), off by 6e-04 | 1,418× (115), off by 6e-04 | 5,074× (413), off by 6e-04 | 14,828× (1,207), off by 6e-04 | - |
| C6/fuse | 0.085 | 72× (6.09) | 65× (5.49), off by 4e-04 | 25× (2.10) | 2,155× (183) | 12× (1.01) | 80× (6.80) | 265× (22.6) | failed | 68× (5.80) | failed | 2,077× (177), off by 4e-04 | 1,723× (146), off by 4e-04 | 6,096× (518), off by 4e-04 | 14,274× (1,213), off by 4e-04 | - |
| C7 | 0.17 | 143× (24.8) | 27× (4.68), off by 4e-04 | 165× (28.7) | 899× (156) | 13× (2.29) | 226× (39.2) | 165× (28.7) | failed | 53× (9.29) | failed | 240× (41.7), off by 4e-04 | 350× (60.8), off by 4e-04 | 2,458× (427), off by 4e-04 | 5,935× (1,031), off by 4e-04 | - |
| C8/sphere-box | 0.056 | 42× (2.31) | 108× (5.99), off by 1e-03 | 8.4× (0.46) | 93× (5.16) | 9.3× (0.52) | 30× (1.68) | 31× (1.73) | failed | 43× (2.37) | failed | 915× (50.8), off by 1e-03 | 11,666× (648), off by 1e-03 | 6,150× (342), off by 1e-03 | 2,353× (131), off by 1e-03 | - |
| C8/sphere+sphere | 0.047 | 159× (7.52) | 284× (13.4), off by 1e-03 | 6.9× (0.33) | 1,609× (75.9) | 9.6× (0.45) | 52× (2.43) | over 20 s | failed | 76× (3.57) | failed | 2,302× (109), off by 9e-04 | over 30 s | 14,702× (693), off by 9e-04 | wrong | - |
| C8/cone-cylinder | 0.17 | 200× (33.2) | 26× (4.29), off by 4e-04 | 184× (30.6) | 789× (131) | 19× (3.12) | 121× (20.1) | 143× (23.8) | - | 55× (9.11) | failed | 269× (44.7), off by 4e-04 | 410× (68.2), off by 4e-04 | 2,782× (462), off by 4e-04 | 6,520× (1,084), off by 4e-04 | - |
| C8/torus-box | 0.037 | 48× (1.81) | 548× (20.5), off by 8e-04 | 14× (0.52) | 181× (6.79) | 14× (0.54) | 112× (4.18) | over 20 s | failed | 58× (2.17) | failed | 2,538× (95.0), off by 8e-04 | 40,000× (1,497), off by 8e-04 | 17,591× (659), off by 8e-04 | 10,117× (379), off by 8e-04 | - |
| C8/torus*cylinder | 0.30 | 101× (29.8) | 28× (8.17), off by 6e-04 | 117× (34.8) | 544× (161) | 16× (4.72) | 300× (88.9) | 86× (25.6) | wrong | 16× (4.82) | failed | 226× (67.1), off by 6e-04 | 1,610× (478), off by 6e-04 | 2,162× (642), off by 6e-04 | 1,599× (475), off by 6e-04 | - |
| C9/L1/seq | 0.41 | 34× (14.1) | 1.8× (0.73) | 13× (5.44) | 9.5× (3.90) | 11× (4.59) | 7.3× (2.98) | 26× (10.5) | 191× (78.1) | 32× (13.0) | failed | over 30 s | 43× (17.8) | 43× (17.7) | failed | - |
| C9/L1/multi | 0.44 | 27× (11.7) | 1.7× (0.73) | 12× (5.40) | 6.3× (2.75) | 42× (18.4) | - | 25× (10.7) | 176× (76.6) | 26× (11.3) | - | - | 41× (18.1) | 28× (12.1) | failed | - |
| C9/L2/seq | 9.31 | 48× (449) | 2.8× (26.5) | 36× (335) | 33× (311) | 25× (232) | 29× (271) | 44× (413) | failed | 70× (655) | failed | over 30 s | 75× (699) | 203× (1,888) | failed | - |
| C9/L2/multi | 8.15 | 26× (209) | 1.7× (14.1) | 20× (160) | 26× (216) | 77× (630) | - | wrong | failed | 38× (311) | - | - | 53× (434) | 59× (479) | failed | - |
| C9/L3/seq | 379 | over 60 s | 5.4× (2,035) | over 25 s |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C9/L3/multi | 196 | 90× (17,622) | 1.8× (358) | 92× (17,975) |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C10/tangent-hole | 0.053 | 51× (2.71) | 31× (1.65), off by 1e-04 | 19× (1.02) | failed | 20× (1.04) | - | 58× (3.09) | failed | 55× (2.92) | failed | failed | 384× (20.4), off by 7e-05 | 6,146× (326), off by 1e-04 | failed | - |
| C10/tangent-boss | 0.044 | 36× (1.59) | 24× (1.05), off by 7e-05 | 10.0× (0.44) | 285× (12.6) | 15× (0.64) | 53× (2.33) | 28× (1.24) | failed | 52× (2.29) | failed | 169× (7.51), off by 7e-05 | 3,255× (144), off by 7e-05 | 6,889× (305), off by 7e-05 | failed | - |
| C10/cyl+cyl-tangent | 0.053 | 78× (4.08) | 20× (1.07), off by 4e-04 | 18× (0.95) | 571× (30.1) | 25× (1.31) | 69× (3.65) | 75× (3.93) | failed | 86× (4.51) | failed | 18× (0.95), off by 4e-04 | 704× (37.1), off by 4e-04 | 9,639× (508), off by 4e-04 | failed | - |
| C10/cyl-cyl-inner-tangent | 0.052 | 49× (2.53) | 45× (2.34), off by 4e-04 | 15× (0.79) | failed | 31× (1.62) | - | 47× (2.44) | failed | wrong | failed | failed | 769× (40.1), off by 9e-03 | 8,946× (467), off by 4e-04 | failed | - |
| C10/coincident-wall | 0.038 | 65× (2.47) | 229× (8.68), off by 1e-04 | 47× (1.79) | 551× (20.8) | 36× (1.36) | 244× (9.24) | 157× (5.93) | 230× (8.71) | 396× (15.0) | failed | 1,735× (65.7), off by 1e-04 | 7,733× (293), off by 1e-04 | 9,862× (373), off by 1e-04 | failed | - |
| C10/same-hole-again | 0.027 | 56× (1.50) | 142× (3.78), off by 1e-04 | 59× (1.58) | 657× (17.5) | 52× (1.40) | 304× (8.12) | 121× (3.22) | 230× (6.13) | 578× (15.4) | failed | 2,901× (77.4), off by 1e-04 | 11,799× (315), off by 1e-04 | 14,464× (386), off by 1e-04 | failed | - |
| C11/fillet-box12 | no function | 5.79 | - | 3.44 | 1.48 | 0.36 | wrong | 23.4 | - | 2.05 | - | - | - | - | - | - |
| C11/bracket-fillet1 | no function | 6.18 | - | 0.82 | 1.74 | 5.53 | 3.28 | 4.22 | - | 1.10 | - | - | - | - | - | - |
| C11/bracket-fillet2 | no function | 11.6 | - | 2.32 | 12.3 | failed | failed | 17.0 | - | 3.07 | - | - | - | - | - | - |
| C11/chamfer-box12 | no function | 5.47 | - | 37.1 | 1.08 | - | 59.4 | 15.0 | - | failed | - | - | - | - | - | - |
| C12 | no function | 3.85 | - | 0.31 | 0.76 | 16.0 | 0.29 | 7.49 | - | 0.070 | - | - | - | - | - | - |
| C13/slab-box | 0.64 | 79× (50.9) | - | - | - | - | - | - | - | 63× (40.5) | - | - | - | - | - | - |
| C13/slab-slab | 2.64 | 49× (129) | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - |
| C13/slab+slab | 2.63 | 51× (133) | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - |
| C13/slab*slab | 2.57 | 51× (132) | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - |
| C14/gap/1e-9 | 0.060 | 22× (1.34) | 2.1× (0.13), off by 5e-11 | 16× (0.95) | 7.4× (0.44) | 12× (0.70) | 3.5× (0.21) | 8.0× (0.48) | 14× (0.83) | 23× (1.37) | 15× (0.92) | **1.4×** (0.083) | 27× (1.63) | 8.6× (0.51) | failed | - |
| C14/overlap/1e-9 | 0.060 | 26× (1.54) | 1.8× (0.11), off by 2e-11 | 16× (0.97) | 7.9× (0.47) | 14× (0.86) | 3.3× (0.20) | 7.6× (0.45) | 9.7× (0.58) | 23× (1.37) | failed | 90× (5.36) | 46× (2.75) | 67× (4.03) | failed | - |
| C14/step/1e-9 | 0.16 | 20× (3.24) | **0.8×** (0.13), off by 2e-11 | 12× (2.00) | 5.8× (0.92) | 9.1× (1.46) | 2.9× (0.47) | 8.0× (1.28) | 122× (19.5) | 15× (2.45) | failed | 37× (5.86) | 48× (7.65) | 28× (4.54) | failed | - |
| C14/gap/1e-7 | 0.084 | 17× (1.40) | **1.3×** (0.11), off by 5e-09 | 16× (1.37) | failed | 12× (1.02) | 2.4× (0.20) | 6.4× (0.54) | 4.6× (0.39) | 15× (1.27) | 12× (1.00) | **1.0×** (0.081) | 21× (1.77) | 6.9× (0.58) | failed | - |
| C14/overlap/1e-7 | 0.079 | 20× (1.58) | **1.3×** (0.11), off by 2e-09 | 20× (1.54) | 6.4× (0.50) | 9.4× (0.74) | 2.8× (0.22) | 6.7× (0.53) | 8.4× (0.66) | 18× (1.44) | failed | 58× (4.57) | 24× (1.90) | 38× (2.98) | failed | - |
| C14/step/1e-7 | 0.19 | 19× (3.49) | **0.7×** (0.13), off by 2e-09 | 15× (2.70) | failed | 8.1× (1.50) | 2.4× (0.45) | 7.3× (1.36) | 72× (13.3) | 15× (2.73) | failed | 34× (6.33) | 56× (10.4) | 20× (3.72) | failed | - |
| C14/gap/1e-5 | 0.061 | 9.9× (0.61) | **1.2×** (0.073) | 11× (0.68) | 13× (0.80) | 15× (0.93) | failed | 5.2× (0.32) | 4.9× (0.30) | 19× (1.19) | 15× (0.92) | **1.3×** (0.081) | 27× (1.63) | 7.6× (0.47) | failed | - |
| C14/overlap/1e-5 | 0.11 | 38× (4.01) | **1.0×** (0.11) | 9.2× (0.99) | 5.2× (0.56) | 11× (1.22) | 1.9× (0.20) | 3.3× (0.35) | 5.0× (0.53) | 15× (1.59) | 17× (1.78) | 31× (3.31) | 32× (3.41) | 25× (2.70) | failed | - |
| C14/step/1e-5 | 0.16 | 21× (3.38) | **1.4×** (0.22) | 8.9× (1.41) | 5.4× (0.86) | 9.3× (1.48) | failed | 7.2× (1.15) | 49× (7.72) | 28× (4.38) | failed | 44× (6.98) | 65× (10.3) | 34× (5.39) | failed | - |
| C14/gap/1e-3 | 0.071 | 11× (0.79) | **1.4×** (0.099) | 9.2× (0.65) | 12× (0.83) | 13× (0.94) | 2.3× (0.16) | 4.5× (0.32) | 3.7× (0.26) | 16× (1.16) | 9.6× (0.68) | **1.1×** (0.081) | 22× (1.58) | 13× (0.91) | failed | - |
| C14/overlap/1e-3 | 0.12 | 28× (3.36) | **0.9×** (0.11) | 8.2× (0.97) | 4.7× (0.56) | 9.3× (1.11) | 3.0× (0.36) | 3.6× (0.43) | 6.4× (0.76) | 15× (1.73) | 19× (2.29) | 34× (4.08) | 28× (3.38) | 32× (3.81) | failed | - |
| C14/step/1e-3 | 0.19 | 17× (3.27) | **0.9×** (0.17) | 6.1× (1.15) | 4.7× (0.89) | 7.7× (1.45) | 2.6× (0.48) | 5.9× (1.10) | 65× (12.2) | 17× (3.10) | failed | 31× (5.73) | 56× (10.5) | 29× (5.34) | failed | - |
| C15/plate32 | 6.09 | 3,372× (20,538) | - | over 25 s |  |  |  |  |  | 98× (598) |  |  |  |  |  |  |
| C15/ball | 0.80 | 55× (43.9) | - | 34× (27.3) | 27× (21.6) | 37× (29.6) | 16× (12.6) | wrong | failed | 53× (42.0) | failed | - | - | - | failed | - |
| C15/ring | 0.76 | 76× (58.3) | - | 30× (23.0) | 26× (20.1) | 42× (31.7) | 48× (36.4) | wrong | - | 33× (25.0) | failed | - | over 10 s | - | failed | - |
| C15/slab | 6.17 | 20× (124) | - | - | - | - | - | - | - | 30× (184) | - | - | - | - | - | - |
| C15/rounded-block | no function | 15.9 | - | 12.1 | 6.03 | 11.5 | 41.9 | wrong | - | 10.3 | - | - | - | - | - | - |
| C15/bracket | no function | 14.0 | - | 9.04 | 4.79 | failed | failed | wrong | - | 6.77 | - | - | - | - | - | - |
| C16/mass/plate32 | 0.16 | 535× (86.2) | over 30 s | over 25 s |  |  |  |  |  | 1,069× (172) |  |  |  |  |  |  |
| C16/mass/bracket | no function | 0.73 | - | 0.28 | 11.2 | failed | failed | 146 | - | 1.31 | - | - | - | - | - | - |
| C16/points/plate10 | 7.43 | 4,318× (32,103) | 13× (96.4) | over 25 s |  |  |  |  |  | 433× (3,217) |  |  |  |  |  |  |
| C16/rays/plate10 | 33.7 | 638× (21,494) | 43× (1,447) | over 25 s |  |  |  |  |  | 48× (1,627) |  |  |  |  |  |  |
| C16/points/ring | 15.8 | 172× (2,721) | wrong | 45× (709) |  |  |  |  |  | 180× (2,844) |  |  |  |  |  |  |
| C16/rays/ring | 319 | 2.2× (709) | wrong | 2.8× (882) |  |  |  |  |  | 4.7× (1,511) |  |  |  |  |  |  |
| C16/points/bracket | no function | 7,453 | - | 353 |  |  |  |  |  | 3,095 |  |  |  |  |  |  |
| C16/rays/bracket | no function | 1,696 | - | 647 |  |  |  |  |  | 2,138 |  |  |  |  |  |  |
| C17/export | 4.75 | 342× (1,624) | - | over 25 s |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C17/import | 18.6 | 190× (3,524) | - | over 25 s |  |  |  |  |  | 4.8× (89.3) |  |  |  |  |  |  |
| C19/boxes | 0.012 | 95× (1.16) | 2.6× (0.032), off by 4e-12 | 2.7× (0.033) | 49× (0.60) | - | - | - | - | 1.7× (0.021) | - | - | - | - | - | - |
| C19/boxes/again | 0.009 | 124× (1.15) | 3.3× (0.031), off by 4e-12 | 4.4× (0.040) | 49× (0.45) | - | - | - | - | 2.2× (0.020) | - | - | - | - | - | - |
| C19/rods | 0.010 | 362× (3.59) | 2,701× (26.8), off by 7e-07 | 571× (5.66) | 2,110× (20.9) | - | - | - | - | wrong | - | - | - | - | - | - |
| C19/rods/again | 0.009 | 393× (3.58) | 2,942× (26.8), off by 7e-07 | 222× (2.02) | 2,418× (22.0) | - | - | - | - | wrong | - | - | - | - | - | - |
| C19/rings | 0.017 | 360× (6.11) | over 30 s | 4,316× (73.3) | 1,904× (32.3) | - | - | - | - | wrong | - | - | over 10 s | - | - | - |
| C19/rings/again | 0.016 | 406× (6.31) | over 30 s | 416× (6.47) | 1,853× (28.8) | - | - | - | - | wrong | - | - | over 10 s | - | - | - |
| C19/cone-ring | 0.029 | 260× (7.46) | 69,799× (2,006), off by 9e-04 | 3,688× (106) | 1,648× (47.4) | - | - | - | - | wrong | - | - | - | - | - | - |
| C19/cone-ring/again | 0.025 | 306× (7.60) |  | 3,085× (76.7) | 1,911× (47.5) | - | - | - | - | wrong | - | - | - | - | - | - |
| C19/slab-ball | 0.60 | 4.4× (2.62) |  | - | - | - | - | - | - | wrong | - | - | - | - | - | - |
| C19/slab-ball/again | 0.12 | 21× (2.62) |  | - | - | - | - | - | - | wrong | - | - | - | - | - | - |
| C19/slab-ring | 0.63 | 5.7× (3.65) |  | - | - | - | - | - | - | wrong | - | - | - | - | - | - |
| C19/slab-ring/again | 0.17 | 21× (3.62) |  | - | - | - | - | - | - | wrong | - | - | - | - | - | - |
| C19/slab-slab | 5.89 | 6.3× (37.1) |  | - | - | - | - | - | - | wrong | - | - | - | - | - | - |
| C19/slab-slab/again | 3.63 | 11× (39.9) |  | - | - | - | - | - | - | wrong | - | - | - | - | - | - |
| C19/plate10-pin | 0.048 | 198× (9.42) |  | 2,047× (97.6) | over 20 s | - | - | - | over 20 s | wrong | - | - | over 10 s | - | - | - |
| C19/plate10-pin/again | 0.026 | 282× (7.43) |  | 446× (11.8) | over 20 s | - | - | - | over 20 s | wrong | - | - | over 10 s | - | - | - |
| C19/plate10-plate10 | 2.21 | 418× (922) |  | 560× (1,238) |  |  |  |  |  | 10× (22.6) |  |  |  |  |  |  |
| C19/plate10-plate10/again | 2.29 | 494× (1,130) |  | over 20 s | over 20 s | - | - | - | over 20 s | 9.8× (22.3) | - | - | over 10 s | - | - | - |
| C19/random | 5.03 | wrong |  | 1,506× (7,577) |  |  |  |  |  | wrong |  |  |  |  |  |  |
| C20/assembly1000 | 4.79 | 158× (756) |  | over 25 s |  |  |  |  |  | - |  |  |  |  |  |  |
| C21/block-hole | 0.054 | not checked |  | 16× (0.88) | 1,260× (68.0) | - | - | - | - | wrong | - | - | - | - | failed | - |
| C21/torus | 0.090 | not checked |  | 357× (32.0) | 3,147× (282) | - | - | - | - | wrong | - | - | over 10 s | - | - | - |
| C21/plate32 | 7.10 | over 60 s |  | over 25 s |  |  |  |  |  | wrong |  |  |  |  |  |  |
| C21/plate32-across | 2.87 | over 60 s |  | over 25 s |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C21/menger2 | 0.78 | not checked |  | 82× (63.9) | 113× (87.5) | - | - | - | failed | **0.2×** (0.14) | - | - | - | - | failed | - |
| C21/slab | 0.79 | not checked |  | - | - | - | - | - | - | 12× (9.29) | - | - | - | - | - | - |
| C22/block-hole | 0.12 | 28× (3.34) |  | 14× (1.69) | 825× (98.8) | - | - | - | - | 31× (3.69) | - | - | - | - | failed | - |
| C22/torus | 0.25 | 127× (31.8) |  | 208× (51.9) | 1,505× (376) | - | - | - | - | 45× (11.2) | - | - | - | - | - | - |
| C22/plate32 | 19.5 | 43× (840) |  | over 25 s |  |  |  |  |  | 25× (480) |  |  |  |  |  |  |
| C22/plate32-across | 7.04 | 100× (706) |  | over 25 s |  |  |  |  |  | 66× (468) |  |  |  |  |  |  |
| C22/menger2 | 2.33 | 28× (64.6) |  | 47× (110) | 42× (98.7) | - | - | - | failed | 23× (53.9) | - | - | - | - | failed | - |
| C22/slab | 1.41 | 32× (44.7) |  | - | - | - | - | - | - | 49× (69.2) | - | - | - | - | - | - |
| C23/H50/build | 2.53 | 137× (347) |  | 62× (156) | over 20 s | 87× (220) | over 20 s | 63× (161) | - | 92× (233) | failed | over 30 s | over 30 s | over 20 s | failed | - |
| C23/H50/change | 1.52 | 254× (385) |  | 91× (138) | over 20 s | 143× (217) | over 20 s | 186× (282) | - | 148× (224) | failed | over 30 s | over 30 s | over 20 s | failed | - |
| C23/H100/build | 3.67 | 401× (1,471) |  | 197× (721) | over 20 s | 217× (795) | over 20 s | 249× (912) | - | 258× (945) | failed | over 30 s | over 10 s |  | failed | - |
| C23/H100/change | 3.59 | 447× (1,602) |  | 199× (713) | over 20 s | 216× (775) | over 20 s | over 20 s | - | 260× (934) | failed | over 30 s | over 10 s |  | failed | - |
| C23/H200/build | 15.6 | 371× (5,782) |  | over 25 s |  |  |  |  |  | 215× (3,339) |  |  |  |  |  |  |
| C23/H200/change | 9.45 | 614× (5,803) |  | over 25 s |  |  |  |  |  | 357× (3,369) |  |  |  |  |  |  |
| C24/place | 0.054 | 26× (1.42) |  | 2,193× (119) |  |  |  |  |  | 1,049× (56.8) |  |  |  |  |  |  |
| C24/mass | 0.039 | 54,581× (2,138) |  | 85,701× (3,357) |  |  |  |  |  | 38,655× (1,514) |  |  |  |  |  |  |
| C25/field-box | 1.08 | 64× (69.5) |  | 88× (94.9) | - | - | - | - | - | 22× (23.8) | - | - | - |  | - | - |
| C25/field-field | 6.98 | 20× (139) |  | 36× (249) | - | - | - | - | - | wrong | - | - | - |  | - | - |
| C25/field+field | 6.72 | 21× (142) |  | 26× (174) | - | - | - | - | - | 13× (85.0) | - | - | - |  | - | - |
| C26/grid3 | 2.94 | 9.4× (27.7) |  | 7.9× (23.1) | 246× (724) | 39× (115) | - | 18× (53.2) | - | 25× (74.0) | - | - | 38× (111) |  | failed | - |
| C26/grid7x4x4 | failed |  |  | 240 | over 20 s | 623 | - | 238 | - | 1,230 | - | - | over 10 s |  | - | - |
| C26/grid6 | 24.4 | 18× (446) |  | 20× (491) | over 20 s | 56× (1,359) | - | 18× (439) |  | 193× (4,724) | - | - | over 10 s |  | - | - |
| C26/grid10 | failed | 2,088 |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C26/wall6 | 4.14 | 13× (53.1) |  | 11× (45.1) | 51× (211) | 28× (117) | - | 19× (77.4) |  | 23× (96.9) | - | - | 24× (101) |  | - | - |
| C26/wall20 | 70.6 | 10× (735) |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C27/read/bracket-5 | 0.34 | 40× (13.5) |  | 40× (13.5) | 37× (12.5) | 15× (5.17) | - | - |  | 2.2× (0.75) | - | - | - |  | - | - |
| C27/cut/bracket-5 | 0.077 | 52× (4.01) |  | 228× (17.6) | 551× (42.6) | 24× (1.82) | - | - |  | 19× (1.46) | - | - | - |  | - | - |
| C27/read/bracket-6 | 0.30 | 37× (11.1) |  | 38× (11.4) | 42× (12.4) | 11× (3.16) | - | - |  | 2.3× (0.70) | - | - | - |  | - | - |
| C27/cut/bracket-6 | 0.061 | 60× (3.68) |  | 198× (12.1) | 659× (40.3) | 29× (1.78) | - | - |  | 24× (1.46) | - | - | - |  | - | - |
| C27/read/wavy-5 | 3.88 | 5.4× (21.0) |  | 13× (51.8) | over 20 s | 4.1× (15.8) | - | - |  | **0.6×** (2.31) | - | - | - |  | - | - |
| C27/cut/wavy-5 | 0.81 | 39× (31.1) |  | 94× (75.9) | over 20 s | 15× (11.9) | - | - |  | 140× (113) | - | - | - |  | - | - |
| C27/read/wavy-6 | 4.01 | 6.5× (26.2) |  | 17× (67.2) | over 20 s | 2.6× (10.3) | - | - |  | **0.5×** (1.95) | - | - | - |  | - | - |
| C27/cut/wavy-6 | 0.78 | 30× (23.6) |  | 74× (57.7) | over 20 s | 11× (8.86) | - | - |  | 116× (91.2) | - | - | - |  | - | - |
| C28/crossing | 0.75 | 44× (32.6) |  | - | - | - | - | - |  | wrong | - | - | - |  | - | 122× (91.2) |
| C28/roof | 0.84 | 18× (15.3) |  | - | - | - | - | - |  | wrong | - | - | - |  | - | 88× (73.9) |

## Time on the wall with as many threads as the kernel likes, least of the runs

The first column is Heartwood in ms. The others are factors, with ms in brackets.

| Case | Heartwood | OpenCASCADE 8.0.1 | Manifold 4.0.0 | springrep 2.6.1 | arris 0.15.0 | cad-kernel 0.42.1 | anvil-brep 0.2.0 | SMLib (smlib-rs) | keel 0.1 (f8b68bb) | brepkit 4.12.12 | truck (32d7780) | CGAL 6.2.1 corefinement | CGAL 6.2.1 Nef polyhedra | geogram 1.10.2 | Cherchi et al. (7bd6c26) | SISL 4.7 (3eab298) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| C1 | 0.040 | 41× (1.65) | 43× (1.73), off by 2e-05 | 10× (0.42) | 1,286× (51.2) | 26× (1.02) | 304× (12.1) | 298× (11.9) | 142× (5.65) | 33× (1.33) | failed | 2,540× (101), off by 2e-05 | 898× (35.7), off by 2e-05 | 8,780× (349), off by 2e-05 | 23,804× (947), off by 2e-05 | - |
| C2 | 0.081 | 34× (2.80) | 1.6× (0.13) | 10× (0.85) | 7.0× (0.57) | 13× (1.06) | 5.1× (0.41) | 12× (0.94) | 14× (1.14) | 46× (3.77) | 5.2× (0.42) | 2.2× (0.18) | 6.4× (0.52) | 19× (1.53) | 12× (0.94) | - |
| C3 | 0.077 | 17× (1.28) | **1.5×** (0.11) | 8.6× (0.66) | 6.8× (0.53) | 14× (1.04) | 2.7× (0.20) | 17× (1.29) | 116× (8.96) | 51× (3.92) | failed | 3.3× (0.26) | 55× (4.26) | 21× (1.63) | wrong | - |
| C4/N4/seq | 0.36 | 165× (59.2) | 1,620× (581), off by 2e-04 | 282× (101) | over 20 s | 335× (120) | 1,228× (440) | 671× (241) | 3,166× (1,136) | 298× (107) | over 20 s | 16,863× (6,050), off by 2e-04 | over 30 s | over 20 s | over 20 s | - |
| C4/N4/multi | 0.29 | 40× (11.9) | 225× (66.0), off by 2e-04 | 53× (15.7) | 1,740× (511) | 4,026× (1,183) | - | 1,712× (503) | 3,484× (1,023) | 56× (16.5) | - | - | 76,221× (22,386), off by 2e-04 | 29,355× (8,622), off by 2e-04 | 17,104× (5,023), off by 2e-04 | - |
| C4/N10/seq | 3.24 | 383× (1,240) | 2,954× (9,562), off by 2e-04 | 714× (2,312) | over 20 s | 706× (2,284) | over 20 s | 1,109× (3,589) | over 20 s | 714× (2,309) | failed | over 30 s | over 30 s | over 20 s | over 20 s | - |
| C4/N10/multi | 1.47 | 51× (75.5) | 315× (461), off by 2e-04 | 120× (176) | over 20 s | 4,970× (7,292) | - | 3,087× (4,528) | over 20 s | 44× (64.9) | - | - | over 30 s | - | - | - |
| C4/N32/seq | 158 | over 60 s | over 30 s | over 25 s |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C4/N32/multi | 17.8 | 92× (1,638) | 408× (7,248), off by 2e-04 | over 25 s |  |  |  |  |  | 92× (1,641) |  |  |  |  |  |  |
| C5 | 0.38 | 590× (221) | 1,846× (692), off by 2e-04 | over 25 s |  |  |  |  |  | 1,968× (738) |  |  |  |  |  |  |
| C6/common | 0.087 | 67× (5.79) | 50× (4.31), off by 6e-04 | 91× (7.92) | 5,245× (455) | 11× (0.97) | 224× (19.5) | 773× (67.1) | failed | 136× (11.8) | failed | 6,477× (562), off by 6e-04 | 4,203× (365), off by 6e-04 | 9,522× (827), off by 6e-04 | 18,320× (1,590), off by 6e-04 | - |
| C6/fuse | 0.090 | 67× (6.04) | 60× (5.46), off by 4e-04 | 89× (8.08) | 4,897× (443) | 11× (1.02) | 232× (20.9) | 900× (81.4) | failed | 129× (11.7) | failed | 5,905× (534), off by 4e-04 | 4,819× (436), off by 4e-04 | 11,300× (1,022), off by 4e-04 | 26,949× (2,436), off by 4e-04 | - |
| C7 | 0.18 | 139× (24.6) | 26× (4.65), off by 4e-04 | 634× (112) | 1,997× (354) | 13× (2.38) | 2,000× (355) | 547× (97.0) | failed | 135× (24.0) | failed | 706× (125), off by 4e-04 | 1,115× (198), off by 4e-04 | 4,771× (846), off by 4e-04 | 9,816× (1,741), off by 4e-04 | - |
| C8/sphere-box | 0.061 | 37× (2.29) | 136× (8.35), off by 1e-03 | 7.6× (0.47) | 155× (9.49) | 8.5× (0.52) | 30× (1.82) | 131× (8.07) | failed | 42× (2.60) | failed | 2,448× (150), off by 1e-03 | 43,376× (2,663), off by 1e-03 | 11,241× (690), off by 1e-03 | 2,403× (148), off by 1e-03 | - |
| C8/sphere+sphere | 0.055 | 129× (7.08) | 242× (13.2), off by 1e-03 | 6.0× (0.33) | 3,204× (175) | 8.2× (0.45) | 117× (6.41) | over 20 s | failed | 103× (5.65) | failed | 5,849× (320), off by 9e-04 | over 30 s | 25,594× (1,400), off by 9e-04 | wrong | - |
| C8/cone-cylinder | 0.17 | 193× (32.8) | 25× (4.25), off by 4e-04 | 719× (122) | 1,799× (306) | 31× (5.20) | 376× (64.0) | 577× (98.3) | - | 100× (17.0) | failed | 788× (134), off by 4e-04 | 1,335× (227), off by 4e-04 | 5,527× (941), off by 4e-04 | 11,465× (1,951), off by 4e-04 | - |
| C8/torus-box | 0.044 | 41× (1.81) | 456× (20.3), off by 8e-04 | 12× (0.52) | 289× (12.8) | 12× (0.55) | 273× (12.1) | over 20 s | failed | 93× (4.14) | failed | 6,517× (290), off by 8e-04 | 129,754× (5,774), off by 8e-04 | 29,205× (1,300), off by 8e-04 | 17,415× (775), off by 8e-04 | - |
| C8/torus*cylinder | 0.30 | 84× (24.9) | 27× (8.10), off by 6e-04 | 495× (147) | 1,322× (393) | 22× (6.64) | 1,190× (354) | 288× (85.6) | wrong | 29× (8.74) | failed | 666× (198), off by 6e-04 | 4,709× (1,401), off by 6e-04 | 4,282× (1,274), off by 6e-04 | 1,848× (550), off by 6e-04 | - |
| C9/L1/seq | 0.41 | 34× (13.9) | 1.8× (0.74) | 57× (23.4) | 11× (4.45) | 18× (7.19) | 17× (6.95) | 64× (26.3) | 607× (249) | 69× (28.2) | failed | over 30 s | 43× (17.6) | 43× (17.8) | failed | - |
| C9/L1/multi | 0.44 | 26× (11.3) | 1.7× (0.73) | 40× (17.3) | 6.2× (2.71) | 72× (31.4) | - | 121× (53.0) | 528× (231) | 54× (23.8) | - | - | 41× (17.9) | 27× (12.0) | failed | - |
| C9/L2/seq | 9.15 | 48× (444) | 3.0× (27.0) | 148× (1,357) | 85× (780) | 62× (569) | 159× (1,453) | 151× (1,380) | failed | 170× (1,559) | failed | over 30 s | 239× (2,189) | 424× (3,881) | failed | - |
| C9/L2/multi | 8.01 | 26× (207) | 1.7× (13.9) | 78× (625) | 58× (465) | 257× (2,057) | - | wrong | failed | 67× (539) | - | - | 161× (1,287) | 141× (1,130) | failed | - |
| C9/L3/seq | 241 | over 60 s | 10× (2,461) | over 25 s |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C9/L3/multi | 83.4 | 184× (15,306) | 4.2× (354) | 281× (23,415) |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C10/tangent-hole | 0.059 | 46× (2.70) | 28× (1.64), off by 1e-04 | 17× (1.01) | failed | 18× (1.07) | - | 120× (7.06) | failed | 129× (7.58) | failed | failed | 1,138× (67.1), off by 7e-05 | 12,943× (764), off by 1e-04 | failed | - |
| C10/tangent-boss | 0.050 | 32× (1.59) | 21× (1.05), off by 7e-05 | 8.9× (0.44) | 490× (24.5) | 13× (0.65) | 126× (6.30) | 25× (1.26) | failed | 90× (4.50) | failed | 389× (19.5), off by 7e-05 | 8,798× (440), off by 7e-05 | 18,731× (937), off by 7e-05 | failed | - |
| C10/cyl+cyl-tangent | 0.058 | 60× (3.50) | 19× (1.08), off by 4e-04 | 16× (0.95) | 1,026× (59.6) | 23× (1.34) | 200× (11.6) | 204× (11.9) | failed | 305× (17.7) | failed | 17× (0.96), off by 4e-04 | 1,871× (109), off by 4e-04 | 17,470× (1,015), off by 4e-04 | failed | - |
| C10/cyl-cyl-inner-tangent | 0.057 | 45× (2.54) | 41× (2.33), off by 4e-04 | 14× (0.79) | failed | 29× (1.63) | - | 112× (6.41) | failed | wrong | failed | failed | 2,079× (118), off by 9e-03 | 16,048× (915), off by 4e-04 | failed | - |
| C10/coincident-wall | 0.046 | 54× (2.46) | 189× (8.64), off by 1e-04 | 40× (1.82) | 890× (40.6) | 32× (1.44) | 643× (29.3) | 392× (17.9) | 540× (24.6) | 943× (43.0) | failed | 2,944× (134), off by 1e-04 | 19,099× (871), off by 1e-04 | 21,481× (980), off by 1e-04 | failed | - |
| C10/same-hole-again | 0.034 | 44× (1.51) | 109× (3.75), off by 1e-04 | 45× (1.56) | 1,023× (35.3) | 97× (3.35) | 700× (24.2) | 241× (8.30) | 523× (18.0) | 1,493× (51.5) | failed | 6,515× (225), off by 1e-04 | 28,673× (989), off by 1e-04 | 26,692× (921), off by 1e-04 | failed | - |
| C11/fillet-box12 | no function | 5.72 | - | 15.4 | 1.45 | 0.36 | wrong | 71.4 | - | 4.05 | - | - | - | - | - | - |
| C11/bracket-fillet1 | no function | 6.10 | - | 0.81 | 3.73 | 9.44 | 7.24 | 12.0 | - | 1.08 | - | - | - | - | - | - |
| C11/bracket-fillet2 | no function | 11.5 | - | 8.30 | 25.5 | failed | failed | 50.3 | - | 5.04 | - | - | - | - | - | - |
| C11/chamfer-box12 | no function | 5.41 | - | 147 | 1.07 | - | 2,723 | 42.9 | - | failed | - | - | - | - | - | - |
| C12 | no function | 3.83 | - | 0.31 | 0.75 | 29.1 | 0.29 | 23.4 | - | 0.074 | - | - | - | - | - | - |
| C13/slab-box | 0.62 | 36× (22.5) | - | - | - | - | - | - | - | 164× (101) | - | - | - | - | - | - |
| C13/slab-slab | 2.48 | 33× (82.3) | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - |
| C13/slab+slab | 2.48 | 31× (77.9) | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - |
| C13/slab*slab | 2.53 | 36× (91.4) | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - |
| C14/gap/1e-9 | 0.066 | 20× (1.34) | 2.2× (0.14), off by 5e-11 | 14× (0.95) | 6.7× (0.44) | 11× (0.71) | 3.3× (0.21) | 7.3× (0.48) | 13× (0.82) | 60× (3.92) | 18× (1.16) | **1.4×** (0.094) | 25× (1.63) | 8.0× (0.52) | failed | - |
| C14/overlap/1e-9 | 0.065 | 24× (1.54) | 1.9× (0.12), off by 2e-11 | 15× (0.96) | 7.2× (0.47) | 13× (0.86) | 3.0× (0.20) | 7.0× (0.46) | 8.9× (0.58) | 59× (3.83) | failed | 257× (16.8) | 103× (6.75) | 61× (4.00) | failed | - |
| C14/step/1e-9 | 0.12 | 26× (3.22) | **1.2×** (0.14), off by 2e-11 | 65× (8.00) | 7.5× (0.93) | 12× (1.47) | 3.8× (0.47) | 10× (1.27) | 480× (59.0) | 36× (4.43) | failed | 146× (17.9) | 158× (19.4) | 37× (4.50) | failed | - |
| C14/gap/1e-7 | 0.073 | 19× (1.40) | 1.7× (0.12), off by 5e-09 | 18× (1.35) | failed | 14× (1.05) | 2.8× (0.21) | 7.5× (0.55) | 5.4× (0.39) | 18× (1.30) | 1,016× (74.0) | **1.3×** (0.094) | 80× (5.79) | 8.1× (0.59) | failed | - |
| C14/overlap/1e-7 | 0.078 | 20× (1.58) | **1.5×** (0.12), off by 2e-09 | 97× (7.56) | 6.4× (0.50) | 9.6× (0.75) | 2.8× (0.22) | 6.7× (0.53) | 8.3× (0.65) | 52× (4.09) | failed | 109× (8.54) | 24× (1.89) | 38× (2.96) | failed | - |
| C14/step/1e-7 | 0.18 | 20× (3.46) | **0.8×** (0.14), off by 2e-09 | 49× (8.68) | failed | 9.2× (1.62) | 2.5× (0.45) | 7.8× (1.36) | 211× (37.1) | 76× (13.3) | failed | 104× (18.3) | 172× (30.1) | 21× (3.69) | failed | - |
| C14/gap/1e-5 | 0.056 | 11× (0.62) | 1.5× (0.085) | 12× (0.67) | 14× (0.79) | 17× (0.97) | failed | 5.7× (0.32) | 5.5× (0.31) | 28× (1.58) | 150× (8.40) | 1.7× (0.092) | 101× (5.65) | 8.5× (0.47) | failed | - |
| C14/overlap/1e-5 | 0.080 | 43× (3.45) | **1.5×** (0.12) | 12× (0.97) | 6.9× (0.55) | 15× (1.23) | 2.5× (0.20) | 4.4× (0.35) | 6.6× (0.53) | 74× (5.90) | 73× (5.89) | 91× (7.30) | 92× (7.40) | 33× (2.68) | failed | - |
| C14/step/1e-5 | 0.12 | 27× (3.36) | 1.9× (0.23) | 60× (7.41) | 6.8× (0.85) | 12× (1.48) | failed | 9.1× (1.14) | 157× (19.6) | 94× (11.7) | failed | 153× (19.0) | 243× (30.3) | 44× (5.43) | failed | - |
| C14/gap/1e-3 | 0.054 | 15× (0.80) | 2.0× (0.11) | 12× (0.65) | 15× (0.82) | 20× (1.08) | 3.0× (0.17) | 5.9× (0.32) | 4.9× (0.26) | 69× (3.75) | 13× (0.69) | 1.7× (0.092) | 29× (1.58) | 17× (0.91) | failed | - |
| C14/overlap/1e-3 | 0.082 | 41× (3.35) | 1.5× (0.13) | 12× (0.96) | 6.9× (0.56) | 14× (1.13) | 4.4× (0.35) | 5.3× (0.43) | 9.2× (0.75) | 71× (5.76) | 28× (2.26) | 148× (12.0) | 91× (7.40) | 46× (3.78) | failed | - |
| C14/step/1e-3 | 0.15 | 21× (3.24) | **1.2×** (0.18) | 7.4× (1.13) | 5.7× (0.88) | 9.5× (1.46) | 3.1× (0.47) | 7.2× (1.10) | 236× (36.1) | 64× (9.77) | failed | 112× (17.2) | 165× (25.2) | 35× (5.29) | failed | - |
| C15/plate32 | 3.35 | 2,611× (8,760) | - | over 25 s |  |  |  |  |  | 451× (1,515) |  |  |  |  |  |  |
| C15/ball | 0.57 | 63× (35.7) | - | 233× (132) | 73× (41.2) | 104× (59.0) | 82× (46.6) | wrong | failed | 267× (151) | failed | - | - | - | failed | - |
| C15/ring | 0.52 | 92× (48.3) | - | 219× (114) | 76× (39.9) | 126× (66.0) | 211× (110) | wrong | - | 115× (60.3) | failed | - | over 10 s | - | failed | - |
| C15/slab | 2.20 | 33× (71.8) | - | - | - | - | - | - | - | 179× (394) | - | - | - | - | - | - |
| C15/rounded-block | no function | 4.01 | - | 77.5 | 11.5 | 13.7 | 135 | wrong | - | 22.2 | - | - | - | - | - | - |
| C15/bracket | no function | 4.74 | - | 53.9 | 8.75 | failed | failed | wrong | - | 18.8 | - | - | - | - | - | - |
| C16/mass/plate32 | 0.10 | 753× (77.5) | over 30 s | over 25 s |  |  |  |  |  | 5,771× (594) |  |  |  |  |  |  |
| C16/mass/bracket | no function | 0.71 | - | 0.29 | 23.1 | failed | failed | 434 | - | 1.31 | - | - | - | - | - | - |
| C16/points/plate10 | 1.55 | 22,341× (34,544) | 125× (193) | over 25 s |  |  |  |  |  | 7,515× (11,620) |  |  |  |  |  |  |
| C16/rays/plate10 | 5.58 | 2,544× (14,188) | 522× (2,911) | over 25 s |  |  |  |  |  | 1,200× (6,693) |  |  |  |  |  |  |
| C16/points/ring | 2.86 | 1,117× (3,199) | wrong | 304× (869) |  |  |  |  |  | 3,357× (9,612) |  |  |  |  |  |  |
| C16/rays/ring | 29.4 | 25× (742) | wrong | 36× (1,058) |  |  |  |  |  | 190× (5,580) |  |  |  |  |  |  |
| C16/points/bracket | no function | 8,325 | - | 450 |  |  |  |  |  | 12,700 |  |  |  |  |  |  |
| C16/rays/bracket | no function | 1,795 | - | 829 |  |  |  |  |  | 5,165 |  |  |  |  |  |  |
| C17/export | 4.13 | 347× (1,434) | - | over 25 s |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C17/import | 14.6 | 257× (3,736) | - | over 25 s |  |  |  |  |  | 27× (397) |  |  |  |  |  |  |
| C19/boxes | 0.017 | 70× (1.16) | 2.6× (0.042), off by 4e-12 | 2.5× (0.041) | 36× (0.59) | - | - | - | - | 1.7× (0.028) | - | - | - | - | - | - |
| C19/boxes/again | 0.014 | 83× (1.15) | 3.2× (0.044), off by 4e-12 | 3.5× (0.049) | 33× (0.46) | - | - | - | - | 2.0× (0.028) | - | - | - | - | - | - |
| C19/rods | 0.014 | 253× (3.56) | 1,885× (26.6), off by 7e-07 | 6,933× (97.8) | 2,861× (40.3) | - | - | - | - | wrong | - | - | - | - | - | - |
| C19/rods/again | 0.013 | 273× (3.58) | 4,479× (58.7), off by 7e-07 | 462× (6.06) | 3,943× (51.7) | - | - | - | - | wrong | - | - | - | - | - | - |
| C19/rings | 0.021 | 291× (6.05) | over 30 s | 17,953× (373) | 2,970× (61.8) | - | - | - | - | wrong | - | - | over 10 s | - | - | - |
| C19/rings/again | 0.020 | 318× (6.33) | over 30 s | 1,128× (22.5) | 2,830× (56.3) | - | - | - | - | wrong | - | - | over 10 s | - | - | - |
| C19/cone-ring | 0.031 | 258× (8.06) | 134,077× (4,183), off by 9e-04 | 14,217× (444) | 5,036× (157) | - | - | - | - | wrong | - | - | - | - | - | - |
| C19/cone-ring/again | 0.028 | 282× (7.78) |  | 9,162× (253) | 6,031× (166) | - | - | - | - | wrong | - | - | - | - | - | - |
| C19/slab-ball | 0.38 | 6.9× (2.60) |  | - | - | - | - | - | - | wrong | - | - | - | - | - | - |
| C19/slab-ball/again | 0.091 | 29× (2.61) |  | - | - | - | - | - | - | wrong | - | - | - | - | - | - |
| C19/slab-ring | 0.39 | 9.3× (3.62) |  | - | - | - | - | - | - | wrong | - | - | - | - | - | - |
| C19/slab-ring/again | 0.12 | 30× (3.61) |  | - | - | - | - | - | - | wrong | - | - | - | - | - | - |
| C19/slab-slab | 3.65 | 10× (36.7) |  | - | - | - | - | - | - | wrong | - | - | - | - | - | - |
| C19/slab-slab/again | 2.31 | 19× (44.1) |  | - | - | - | - | - | - | wrong | - | - | - | - | - | - |
| C19/plate10-pin | 0.040 | 236× (9.43) |  | 8,560× (342) | over 20 s | - | - | - | over 20 s | wrong | - | - | over 10 s | - | - | - |
| C19/plate10-pin/again | 0.030 | 267× (8.14) |  | 1,038× (31.6) | over 20 s | - | - | - | over 20 s | wrong | - | - | over 10 s | - | - | - |
| C19/plate10-plate10 | 1.39 | 661× (917) |  | 2,326× (3,227) |  |  |  |  |  | 16× (22.1) |  |  |  |  |  |  |
| C19/plate10-plate10/again | 1.32 | 854× (1,130) |  | over 20 s | over 20 s | - | - | - | over 20 s | 17× (21.9) | - | - | over 10 s | - | - | - |
| C19/random | 2.99 | wrong |  | 7,182× (21,468) |  |  |  |  |  | wrong |  |  |  |  |  |  |
| C20/assembly1000 | 1.09 | 688× (748) |  | over 25 s |  |  |  |  |  | - |  |  |  |  |  |  |
| C21/block-hole | 0.053 | not checked |  | 17× (0.88) | 2,991× (158) | - | - | - | - | wrong | - | - | - | - | failed | - |
| C21/torus | 0.076 | not checked |  | 1,709× (131) | 9,911× (758) | - | - | - | - | wrong | - | - | over 10 s | - | - | - |
| C21/plate32 | 3.88 | over 60 s |  | over 25 s |  |  |  |  |  | wrong |  |  |  |  |  |  |
| C21/plate32-across | 1.97 | over 60 s |  | over 25 s |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C21/menger2 | 0.73 | not checked |  | 286× (210) | 262× (192) | - | - | - | failed | **0.2×** (0.15) | - | - | - | - | failed | - |
| C21/slab | 0.78 | not checked |  | - | - | - | - | - | - | 12× (9.67) | - | - | - | - | - | - |
| C22/block-hole | 0.12 | 29× (3.65) |  | 62× (7.72) | 1,785× (221) | - | - | - | - | 29× (3.60) | - | - | - | - | failed | - |
| C22/torus | 0.24 | 130× (31.7) |  | 696× (169) | 3,709× (902) | - | - | - | - | 45× (11.0) | - | - | - | - | - | - |
| C22/plate32 | 12.3 | 68× (832) |  | over 25 s |  |  |  |  |  | 39× (473) |  |  |  |  |  |  |
| C22/plate32-across | 6.30 | 99× (623) |  | over 25 s |  |  |  |  |  | 72× (456) |  |  |  |  |  |  |
| C22/menger2 | 2.31 | 35× (80.5) |  | 171× (394) | 104× (240) | - | - | - | failed | 23× (52.8) | - | - | - | - | failed | - |
| C22/slab | 1.39 | 22× (31.1) |  | - | - | - | - | - | - | 49× (67.7) | - | - | - | - | - | - |
| C23/H50/build | 2.49 | 238× (592) |  | 167× (416) | over 20 s | 232× (577) | over 20 s | 194× (482) | - | 91× (227) | failed | over 30 s | over 30 s | over 20 s | failed | - |
| C23/H50/change | 1.50 | 304× (455) |  | 366× (548) | over 20 s | 376× (562) | over 20 s | 572× (855) | - | 146× (219) | failed | over 30 s | over 30 s | over 20 s | failed | - |
| C23/H100/build | 3.60 | 534× (1,924) |  | 775× (2,788) | over 20 s | 1,014× (3,648) | over 20 s | 913× (3,285) | - | 256× (922) | failed | over 30 s | over 10 s |  | failed | - |
| C23/H100/change | 3.54 | 463× (1,640) |  | 832× (2,946) | over 20 s | 540× (1,913) | over 20 s | over 20 s | - | 257× (910) | failed | over 30 s | over 10 s |  | failed | - |
| C23/H200/build | 13.6 | 639× (8,693) |  | over 25 s |  |  |  |  |  | 239× (3,254) |  |  |  |  |  |  |
| C23/H200/change | 9.26 | 674× (6,237) |  | over 25 s |  |  |  |  |  | 355× (3,284) |  |  |  |  |  |  |
| C24/place | 0.058 | 21× (1.18) |  | 2,511× (144) |  |  |  |  |  | 968× (55.6) |  |  |  |  |  |  |
| C24/mass | 0.038 | 63× (2.40) |  | 115,877× (4,392) |  |  |  |  |  | 38,914× (1,475) |  |  |  |  |  |  |
| C25/field-box | 1.01 | 36× (35.9) |  | 287× (290) | - | - | - | - | - | 23× (23.3) | - | - | - |  | - | - |
| C25/field-field | 6.65 | 13× (88.1) |  | 159× (1,054) | - | - | - | - | - | wrong | - | - | - |  | - | - |
| C25/field+field | 6.63 | 13× (88.9) |  | 66× (439) | - | - | - | - | - | 12× (82.9) | - | - | - |  | - | - |
| C26/grid3 | 1.89 | 26× (50.0) |  | 29× (54.1) | 794× (1,502) | 203× (384) | - | 84× (158) | - | 38× (72.3) | - | - | 226× (428) |  | failed | - |
| C26/grid7x4x4 | failed |  |  | 1,109 | over 20 s | 5,329 | - | 767 | - | 1,201 | - | - | over 10 s |  | - | - |
| C26/grid6 | 16.3 | 38× (621) |  | 65× (1,055) | over 20 s | 163× (2,664) | - | 81× (1,322) |  | 338× (5,507) | - | - | over 10 s |  | - | - |
| C26/grid10 | failed | 5,264 |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C26/wall6 | 4.06 | 14× (57.2) |  | 16× (66.4) | 126× (514) | 48× (195) | - | 57× (234) |  | 27× (109) | - | - | 79× (321) |  | - | - |
| C26/wall20 | 20.2 | 53× (1,066) |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C27/read/bracket-5 | 0.34 | 21× (7.11) |  | 39× (13.3) | 72× (24.3) | 21× (7.18) | - | - |  | 2.2× (0.76) | - | - | - |  | - | - |
| C27/cut/bracket-5 | 0.083 | 40× (3.33) |  | 276× (22.9) | 1,209× (100) | 22× (1.82) | - | - |  | 42× (3.45) | - | - | - |  | - | - |
| C27/read/bracket-6 | 0.30 | 32× (9.47) |  | 43× (12.9) | 81× (24.2) | 18× (5.35) | - | - |  | 2.5× (0.74) | - | - | - |  | - | - |
| C27/cut/bracket-6 | 0.071 | 47× (3.30) |  | 224× (15.8) | 1,273× (89.7) | 26× (1.84) | - | - |  | 47× (3.32) | - | - | - |  | - | - |
| C27/read/wavy-5 | 3.83 | 5.8× (22.1) |  | 16× (61.7) | over 20 s | 6.7× (25.5) | - | - |  | **1.2×** (4.41) | - | - | - |  | - | - |
| C27/cut/wavy-5 | 0.78 | 31× (24.4) |  | 125× (97.0) | over 20 s | 30× (23.1) | - | - |  | 290× (226) | - | - | - |  | - | - |
| C27/read/wavy-6 | 3.83 | 8.6× (33.0) |  | 24× (92.8) | over 20 s | 4.0× (15.3) | - | - |  | **0.6×** (2.48) | - | - | - |  | - | - |
| C27/cut/wavy-6 | 0.69 | 35× (24.0) |  | 98× (67.7) | over 20 s | 21× (14.5) | - | - |  | 259× (179) | - | - | - |  | - | - |
| C28/crossing | 0.74 | 47× (35.0) |  | - | - | - | - | - |  | wrong | - | - | - |  | - | 249× (184) |
| C28/roof | 0.75 | 20× (15.1) |  | - | - | - | - | - |  | wrong | - | - | - |  | - | 193× (145) |

## Memory by which the process grows at its peak, on one thread

The first column is Heartwood in MB. The others are factors, with MB in brackets.

| Case | Heartwood | OpenCASCADE 8.0.1 | Manifold 4.0.0 | springrep 2.6.1 | arris 0.15.0 | cad-kernel 0.42.1 | anvil-brep 0.2.0 | SMLib (smlib-rs) | keel 0.1 (f8b68bb) | brepkit 4.12.12 | truck (32d7780) | CGAL 6.2.1 corefinement | CGAL 6.2.1 Nef polyhedra | geogram 1.10.2 | Cherchi et al. (7bd6c26) | SISL 4.7 (3eab298) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| C1 | 0.025 |  |  | 0.025 | 208× (5.11) | 0.078 | 12× (0.30) | 0.098 |  | 0.18 | over 20 s | - | - |  | 4,840× (119) | - |
| C2 | 0.029 |  |  | 0.025 | 0.11 | 0.14 | 0.012 | 0.23 |  | 0.16 | 0.070 | - | - |  | 4,107× (118) | - |
| C3 | 0.029 |  |  | 0.12 | 0.11 | 0.025 | 0.000 | 17× (0.49) |  | 0.004 | failed | - | - |  | wrong | - |
| C4/N4/seq | 0.10 |  |  | 15× (1.49) | over 20 s | 12× (1.22) | 10× (1.03) | 7.9× (0.81) |  | 13× (1.31) | over 20 s | - | - |  | over 20 s | - |
| C4/N4/multi | 0.19 |  |  | 4.7× (0.88) | 179× (33.8) | 8.3× (1.57) | - | 20× (3.74) |  | 7.0× (1.31) | - | - | - |  | 714× (135) | - |
| C4/N10/seq | 0.45 |  |  | 17× (7.62) | over 20 s | 12× (5.32) | over 20 s | 8.5× (3.88) |  | 30× (13.4) | failed | - | - |  | over 20 s | - |
| C4/N10/multi | 1.22 |  |  | 4.1× (5.05) | over 20 s | over 20 s | - | 19× (22.9) |  | 3.7× (4.53) | - | - | - |  | - | - |
| C4/N32/seq | 4.26 |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C4/N32/multi | 12.3 |  |  |  |  |  |  |  |  | 3.0× (36.6) |  |  |  |  |  |  |
| C5 | 0.057 |  |  |  |  |  |  |  |  | 393× (22.5) |  |  |  |  |  |  |
| C6/common | 0.025 |  |  | 0.061 | 400× (9.84) | 11× (0.27) | 0.078 | 16× (0.40) |  | 47× (1.16) | failed | - | - |  | over 20 s | - |
| C6/fuse | 0.029 |  |  | 0.082 | 325× (9.33) | 0.20 | 0.082 | 15× (0.43) |  | 41× (1.17) | failed | - | - |  | over 20 s | - |
| C7 | 0.045 |  |  | 27× (1.20) | 174× (7.84) | 0.14 | 27× (1.23) | 14× (0.65) |  | 0.004 | failed | - | - |  | over 20 s | - |
| C8/sphere-box | 0.025 |  |  | 0.10 | 40× (0.97) | 0.057 | 0.020 | 0.21 |  | 0.12 | failed | - | - |  | 5,424× (133) | - |
| C8/sphere+sphere | 0.025 |  |  | 0.029 | 169× (4.16) | 0.057 | 0.12 | over 20 s |  | 26× (0.63) | failed | - | - |  | wrong | - |
| C8/cone-cylinder | 0.049 |  |  | 23× (1.14) | over 20 s | 0.19 | 21× (1.03) | 12× (0.57) |  | 7.9× (0.39) | failed | - | - |  | over 20 s | - |
| C8/torus-box | 0.025 |  |  | 0.094 | 78× (1.92) | 0.000 | 0.21 | over 20 s |  | 0.13 | failed | - | - |  | 6,082× (149) | - |
| C8/torus*cylinder | 0.041 |  |  | 30× (1.21) | 116× (4.74) | 0.12 | 39× (1.59) | 20× (0.81) |  | 8.8× (0.36) | failed | - | - |  | 3,666× (150) | - |
| C9/L1/seq | 0.13 |  |  | 7.5× (0.95) | 2.5× (0.32) | 6.1× (0.77) | 0.090 | 6.6× (0.84) |  | 5.8× (0.74) | failed | - | - |  | failed | - |
| C9/L1/multi | 0.14 |  |  | 7.2× (0.97) | 2.1× (0.28) | 5.3× (0.72) | - | 6.8× (0.93) |  | 4.8× (0.66) | - | - | - |  | failed | - |
| C9/L2/seq | 2.42 |  |  | 4.9× (12.0) | 1.9× (4.56) | 2.7× (6.57) | **1.1×** (2.58) | 3.9× (9.52) |  | 4.3× (10.5) | failed | - | - |  | failed | - |
| C9/L2/multi | 2.63 |  |  | 4.5× (11.8) | 1.7× (4.44) | 23× (61.0) | - | wrong |  | 2.7× (7.14) | - | - | - |  | failed | - |
| C9/L3/seq | 18.3 |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C9/L3/multi | 36.5 |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C10/tangent-hole | 0.025 |  |  | 0.17 | failed | 0.15 | - | 0.13 |  | 0.004 | failed | - | - |  | failed | - |
| C10/tangent-boss | 0.025 |  |  | 0.22 | 108× (2.65) | 0.20 | 0.012 | 0.15 |  | 0.16 | failed | - | - |  | failed | - |
| C10/cyl+cyl-tangent | 0.025 |  |  | 0.041 | 384× (9.42) | 0.17 | 14× (0.34) | 0.057 |  | 0.15 | failed | - | - |  | failed | - |
| C10/cyl-cyl-inner-tangent | 0.025 |  |  | 0.074 | failed | 0.000 | - | 0.098 |  | wrong | failed | - | - |  | over 20 s | - |
| C10/coincident-wall | 0.000 |  |  | 303,104× (0.30) | 4,993,024× (4.99) | 0.19 | 0.029 | 266,240× (0.27) |  | 17,993,728× (18.0) | failed | - | - |  | failed | - |
| C10/same-hole-again | 0.029 |  |  | 0.17 | 171× (4.91) | 0.22 | 0.19 | 0.22 |  | 835× (23.9) | failed | - | - |  | failed | - |
| C11/fillet-box12 | no function |  |  | 0.71 | 0.13 | 0.045 | wrong | 1.34 |  | 0.26 | - | - | - |  | - | - |
| C11/bracket-fillet1 | no function |  |  | 0.14 | 0.69 | 0.69 | 0.049 | 0.43 |  | 0.23 | - | - | - |  | - | - |
| C11/bracket-fillet2 | no function |  |  | 0.27 | 2.12 | failed | failed | 1.10 |  | 0.13 | - | - | - |  | - | - |
| C11/chamfer-box12 | no function |  |  | 1.56 | 0.12 | - | 1.77 | 1.69 |  | failed | - | - | - |  | - | - |
| C12 | no function |  |  | 0.045 | 0.066 | 1.93 | 0.025 | 0.59 |  | 0.000 | - | - | - |  | - | - |
| C13/slab-box | 0.078 |  |  | - | over 20 s | - | - | - |  | 13× (0.98) | - | - | - |  | - | - |
| C13/slab-slab | 0.25 |  |  | - | - | - | - | - |  | wrong | - | - | - |  | - | - |
| C13/slab+slab | 0.28 |  |  | - | - | - | - | - |  | wrong | - | - | - |  | - | - |
| C13/slab*slab | 0.28 |  |  | - | - | - | - | - |  | wrong | - | - | - |  | - | - |
| C14/gap/1e-9 | 0.000 |  |  | 299,008× (0.30) | 0.11 | 0.13 | 0.000 | 258,048× (0.26) |  | 0.082 | 0.000 | - | - |  | failed | - |
| C14/overlap/1e-9 | 0.025 |  |  | 13× (0.33) | 0.10 | 0.094 | 0.000 | 12× (0.29) |  | 0.000 | failed | - | - |  | failed | - |
| C14/step/1e-9 | 0.025 |  |  | 0.22 | 0.10 | 0.16 | 0.074 | 16× (0.39) |  | 0.25 | failed | - | - |  | failed | - |
| C14/gap/1e-7 | 0.025 |  |  | 14× (0.34) | failed | 0.11 | 0.025 | 11× (0.28) |  | 0.14 | 0.000 | - | - |  | failed | - |
| C14/overlap/1e-7 | 0.025 |  |  | 14× (0.34) | 0.086 | 0.098 | 0.000 | 12× (0.29) |  | 0.094 | failed | - | - |  | failed | - |
| C14/step/1e-7 | 0.025 |  |  | 17× (0.43) | failed | 0.17 | 0.000 | 15× (0.37) |  | 0.004 | failed | - | - |  | failed | - |
| C14/gap/1e-5 | 0.025 |  |  | 12× (0.29) | 0.094 | 0.070 | failed | 13× (0.31) |  | 0.10 | 0.000 | - | - |  | failed | - |
| C14/overlap/1e-5 | 0.025 |  |  | 11× (0.26) | 0.10 | 0.14 | 0.025 | 10× (0.26) |  | 0.10 | 0.10 | - | - |  | failed | - |
| C14/step/1e-5 | 0.025 |  |  | 14× (0.34) | 0.12 | 0.16 | failed | 16× (0.39) |  | 18× (0.43) | failed | - | - |  | failed | - |
| C14/gap/1e-3 | 0.025 |  |  | 12× (0.29) | 0.14 | 0.053 | 0.000 | 13× (0.31) |  | 0.086 | 0.000 | - | - |  | failed | - |
| C14/overlap/1e-3 | 0.025 |  |  | 12× (0.28) | 0.11 | 0.14 | 0.070 | 13× (0.32) |  | 0.11 | 0.000 | - | - |  | failed | - |
| C14/step/1e-3 | 0.025 |  |  | 14× (0.34) | 0.14 | 0.14 | 0.000 | 16× (0.39) |  | 0.22 | failed | - | - |  | failed | - |
| C15/plate32 | 16.3 |  |  |  |  |  |  |  |  | 3.0× (49.8) |  |  |  |  |  |  |
| C15/ball | 1.10 |  |  | 5.2× (5.74) | 3.0× (3.27) | 2.6× (2.87) | **1.2×** (1.31) | wrong |  | 7.9× (8.73) | failed | - | - |  | - | - |
| C15/ring | 1.04 |  |  | 5.5× (5.67) | 1.8× (1.84) | 3.4× (3.53) | 2.7× (2.83) | wrong |  | 6.1× (6.32) | failed | - | - |  | - | - |
| C15/slab | 1.61 |  |  | - | - | - | - | - |  | 6.5× (10.5) | - | - | - |  | - | - |
| C15/rounded-block | no function |  |  | 1.01 | 0.78 | 1.50 | 2.68 | wrong |  | 2.38 | - | - | - |  | - | - |
| C15/bracket | no function |  |  | 0.93 | 0.21 | failed | failed | wrong |  | 1.63 | - | - | - |  | - | - |
| C16/mass/plate32 | 0.000 |  |  |  |  |  |  |  |  | 843,776× (0.84) |  |  |  |  |  |  |
| C16/mass/bracket | no function |  |  | 0.037 | 0.000 | failed | failed | 0.000 |  | 0.000 | - | - | - |  | - | - |
| C16/points/plate10 | 3.78 |  |  |  |  |  |  |  |  | **0.1×** (0.27) |  |  |  |  |  |  |
| C16/rays/plate10 | 19.1 |  |  |  |  |  |  |  |  | **0.0×** (0.20) |  |  |  |  |  |  |
| C16/points/ring | 3.83 |  |  |  |  |  |  |  |  | **0.0×** (0.074) |  |  |  |  |  |  |
| C16/rays/ring | 11.6 |  |  |  |  |  |  |  |  | **0.0×** (0.000) |  |  |  |  |  |  |
| C16/points/bracket | no function |  |  |  |  |  |  |  |  | 0.070 |  |  |  |  |  |  |
| C16/rays/bracket | no function |  |  |  |  |  |  |  |  | 0.057 |  |  |  |  |  |  |
| C17/export | 5.65 |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C17/import | 6.58 |  |  |  |  |  |  |  |  | 2.1× (13.7) |  |  |  |  |  |  |
| C19/boxes | 0.000 |  |  | 0.000 | 1,511,424× (1.51) | - | - | - |  | 0.000 | - | - | - |  | - | - |
| C19/boxes/again | 0.000 |  |  | 0.041 | 1,482,752× (1.48) | - | - | - |  | 0.000 | - | - | - |  | - | - |
| C19/rods | 0.025 |  |  | 19× (0.46) | 254× (6.24) | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/rods/again | 0.000 |  |  | 0.15 | 5,844,992× (5.84) | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/rings | 0.025 |  |  | 409× (10.1) | 19× (0.47) | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/rings/again | 0.000 |  |  | 290,816× (0.29) | 266,240× (0.27) | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/cone-ring | 0.025 |  |  | 307× (7.55) | 156× (3.82) | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/cone-ring/again | 0.000 |  |  | 3,592,192× (3.59) | 3,653,632× (3.65) | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/slab-ball | 0.037 |  |  | - | - | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/slab-ball/again | 0.000 |  |  | - | - | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/slab-ring | 0.037 |  |  | - | - | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/slab-ring/again | 0.000 |  |  | - | - | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/slab-slab | 0.21 |  |  | - | - | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/slab-slab/again | 0.012 |  |  | - | - | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/plate10-pin | 0.000 |  |  | 10,547,200× (10.5) | over 20 s | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/plate10-pin/again | 0.000 |  |  | 495,616× (0.50) | over 20 s | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/plate10-plate10 | 0.033 |  |  |  |  |  |  |  |  | 17× (0.54) |  |  |  |  |  |  |
| C19/plate10-plate10/again | 0.000 |  |  | over 20 s | over 20 s | - | - | - |  | 0.17 | - | - | - |  | - | - |
| C19/random | 0.56 |  |  |  |  |  |  |  |  | wrong |  |  |  |  |  |  |
| C20/assembly1000 | 1.45 |  |  |  |  |  |  |  |  | - |  |  |  |  |  |  |
| C21/block-hole | 0.025 |  |  | 0.20 | 349× (8.59) | - | - | - |  | wrong | - | - | - |  | - | - |
| C21/torus | 0.045 |  |  | 30× (1.35) | 204× (9.21) | - | - | - |  | wrong | - | - | - |  | - | - |
| C21/plate32 | 2.97 |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C21/plate32-across | 0.42 |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C21/menger2 | 0.17 |  |  | 33× (5.52) | 14× (2.30) | - | - | - |  | 0.012 | - | - | - |  | - | - |
| C21/slab | 0.13 |  |  | - | - | - | - | - |  | 0.004 | - | - | - |  | - | - |
| C22/block-hole | 0.025 |  |  | 0.22 | 200× (4.92) | - | - | - |  | 25× (0.62) | - | - | - |  | - | - |
| C22/torus | 0.045 |  |  | 43× (1.93) | 155× (6.97) | - | - | - |  | 12× (0.52) | - | - | - |  | - | - |
| C22/plate32 | 7.18 |  |  |  |  |  |  |  |  | 4.4× (31.3) |  |  |  |  |  |  |
| C22/plate32-across | 1.48 |  |  |  |  |  |  |  |  | 16× (24.0) |  |  |  |  |  |  |
| C22/menger2 | 0.71 |  |  | 9.9× (6.99) | 3.2× (2.24) | - | - | - |  | 8.1× (5.77) | - | - | - |  | - | - |
| C22/slab | 0.14 |  |  | - | - | - | - | - |  | 9.7× (1.31) | - | - | - |  | - | - |
| C23/H50/build | 0.43 |  |  | 13× (5.38) | over 20 s | 8.5× (3.63) | over 20 s | 6.7× (2.85) |  | 13× (5.69) | failed | - | - |  | over 20 s | - |
| C23/H50/change | 0.43 |  |  | 11× (4.80) | over 20 s | 7.6× (3.26) | over 20 s | 6.1× (2.63) |  | 13× (5.58) | failed | - | over 30 s |  | over 20 s | - |
| C23/H100/build | 0.78 |  |  | 11× (8.84) | over 20 s | 7.1× (5.58) | over 20 s | 7.4× (5.76) |  | 21× (16.5) | failed | - | - |  | over 20 s | - |
| C23/H100/change | 0.77 |  |  | 11× (8.81) | over 20 s | 7.1× (5.46) | over 20 s | over 20 s |  | 22× (16.8) | failed | - | - |  | over 20 s | - |
| C23/H200/build | 1.59 |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C23/H200/change | 1.43 |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C24/place | 0.24 |  |  |  |  |  |  |  |  | 128× (30.9) |  |  |  |  |  |  |
| C24/mass | 0.000 |  |  |  |  |  |  |  |  | 0.012 |  |  |  |  |  |  |
| C25/field-box | 0.10 |  |  | 44× (4.46) | - | - | - | - |  | 9.0× (0.92) | - | - | - |  | - | - |
| C25/field-field | 0.28 |  |  | 33× (9.29) | - | - | - | - |  | wrong | - | - | - |  | - | - |
| C25/field+field | 0.26 |  |  | 31× (7.91) | - | - | - | - |  | 33× (8.54) | - | - | - |  | - | - |
| C26/grid3 | 1.05 |  |  | 1.8× (1.86) | 4.7× (4.95) | 2.6× (2.78) | - | 1.9× (2.00) |  | 3.1× (3.24) | - | - | - |  | failed | - |
| C26/grid7x4x4 | failed |  |  | 5.84 | over 20 s | 22.6 | - | 5.94 |  | 14.1 | - | - | - |  | - | - |
| C26/grid6 | 2.82 |  |  | 3.3× (9.40) | over 20 s | 17× (48.9) | - | 3.9× (11.0) |  | over 30 s | - | - | - |  | - | - |
| C26/grid10 | failed |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C26/wall6 | 1.22 |  |  | 2.6× (3.14) | 2.5× (3.04) | 2.3× (2.77) | - | 1.8× (2.20) |  | 2.6× (3.23) | - | - | - |  | - | - |
| C26/wall20 | 4.83 |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C27/read/bracket-5 | 0.11 |  |  | 16× (1.75) | 2.7× (0.30) | 6.5× (0.72) | - | - |  | 0.20 | - | - | - |  | - | - |
| C27/cut/bracket-5 | 0.000 |  |  | 970,752× (0.97) | 6,836,224× (6.84) | 0.25 | - | - |  | 0.16 | - | - | - |  | - | - |
| C27/read/bracket-6 | 0.11 |  |  | 15× (1.65) | 2.9× (0.32) | 5.3× (0.58) | - | - |  | 0.23 | - | - | - |  | - | - |
| C27/cut/bracket-6 | 0.000 |  |  | 1,212,416× (1.21) | 7,118,848× (7.12) | 270,336× (0.27) | - | - |  | 0.15 | - | - | - |  | - | - |
| C27/read/wavy-5 | 0.42 |  |  | 9.6× (4.04) | over 20 s | 6.6× (2.76) | - | - |  | 2.1× (0.89) | - | - | - |  | - | - |
| C27/cut/wavy-5 | 0.094 |  |  | 27× (2.54) | over 20 s | 3.7× (0.35) | - | - |  | 30× (2.80) | - | - | - |  | - | - |
| C27/read/wavy-6 | 0.45 |  |  | 8.8× (4.00) | over 20 s | 5.8× (2.62) | - | - |  | **1.4×** (0.66) | - | - | - |  | - | - |
| C27/cut/wavy-6 | 0.086 |  |  | 34× (2.90) | over 20 s | 3.9× (0.33) | - | - |  | 28× (2.45) | - | - | - |  | - | - |
| C28/crossing | 0.26 |  |  | - | - | - | - | - |  | wrong | - | - | - |  | - | - |
| C28/roof | 0.29 |  |  | - | - | - | - | - |  | wrong | - | - | - |  | - | - |

## Memory that a result adds while the solids that it came from are still there

The first column is Heartwood in kB. The others are factors, with kB in brackets.

| Case | Heartwood | OpenCASCADE 8.0.1 | Manifold 4.0.0 | springrep 2.6.1 | arris 0.15.0 | cad-kernel 0.42.1 | anvil-brep 0.2.0 | SMLib (smlib-rs) | keel 0.1 (f8b68bb) | brepkit 4.12.12 | truck (32d7780) | CGAL 6.2.1 corefinement | CGAL 6.2.1 Nef polyhedra | geogram 1.10.2 | Cherchi et al. (7bd6c26) | SISL 4.7 (3eab298) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| C1 | 4.47 |  |  | 4.8× (21.7) | **0.3×** (1.36) | 1.9× (8.65) | **1.1×** (4.86) | 14× (63.2) |  | **1.5×** (6.57) | over 20 s | - | - |  | 5.7× (25.3) | - |
| C2 | 17.4 |  |  | 2.5× (43.7) | **0.4×** (7.03) | **1.0×** (17.0) | **0.5×** (9.34) | 5.9× (103) |  | **0.8×** (13.1) | **0.7×** (12.9) | - | - |  | **0.1×** (0.97) | - |
| C3 | 8.38 |  |  | 3.7× (31.2) | **0.6×** (5.26) | 1.9× (15.5) | **1.1×** (8.90) | 14× (118) |  | 1.6× (13.0) | failed | - | - |  | wrong | - |
| C4/N4/seq | 33.0 |  |  | 11× (365) | over 20 s | **1.0×** (33.9) | **0.6×** (19.2) | 8.6× (283) |  | 7.8× (256) | over 20 s | - | - |  | over 20 s | - |
| C4/N4/multi | 33.0 |  |  | 4.6× (151) | **1.1×** (36.5) | **1.1×** (35.0) | - | 9.5× (315) |  | **0.6×** (21.3) | - | - | - |  | 12× (395) | - |
| C4/N10/seq | 196 |  |  | 13× (2,575) | over 20 s | **1.0×** (192) | over 20 s | 7.7× (1,516) |  | 44× (8,678) | failed | - | - |  | over 20 s | - |
| C4/N10/multi | 197 |  |  | 4.8× (946) | over 20 s | over 20 s | - | 8.7× (1,725) |  | **0.9×** (172) | - | - | - |  | - | - |
| C4/N32/seq | 1,994 |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C4/N32/multi | 1,990 |  |  |  |  |  |  |  |  | **0.9×** (1,868) |  |  |  |  |  |  |
| C5 | 57.5 |  |  |  |  |  |  |  |  | 6.9× (394) |  |  |  |  |  |  |
| C6/common | 10.3 |  |  | **1.4×** (14.7) | **1.0×** (10.4) | **0.8×** (8.16) | **0.4×** (4.53) | 15× (152) |  | **0.3×** (3.29) | failed | - | - |  | over 20 s | - |
| C6/fuse | 10.8 |  |  | 3.2× (34.2) | **1.0×** (10.6) | **0.8×** (8.81) | **0.4×** (4.82) | 20× (219) |  | **0.6×** (6.57) | failed | - | - |  | over 20 s | - |
| C7 | 22.9 |  |  | 15× (352) | **0.8×** (17.2) | 2.1× (48.1) | 8.8× (201) | 10× (237) |  | **0.7×** (17.0) | failed | - | - |  | over 20 s | - |
| C8/sphere-box | 8.03 |  |  | 2.3× (18.4) | **0.2×** (1.50) | **0.8×** (6.21) | **0.4×** (3.25) | 5.3× (43.0) |  | **0.8×** (6.22) | failed | - | - |  | 43× (346) | - |
| C8/sphere+sphere | 5.00 |  |  | 2.9× (14.3) | 1.7× (8.40) | **1.2×** (6.02) | **0.5×** (2.42) | over 20 s |  | **0.2×** (0.77) | failed | - | - |  | wrong | - |
| C8/cone-cylinder | 12.0 |  |  | 20× (235) | over 20 s | 4.7× (56.1) | 8.5× (102) | 17× (199) |  | **1.2×** (14.8) | failed | - | - |  | over 20 s | - |
| C8/torus-box | 6.54 |  |  | 1.7× (11.2) | **0.2×** (1.50) | **0.4×** (2.94) | **0.4×** (2.43) | over 20 s |  | **0.2×** (1.18) | failed | - | - |  | 92× (602) | - |
| C8/torus*cylinder | 35.2 |  |  | 7.1× (250) | **0.6×** (22.3) | 1.8× (64.3) | 4.8× (167) | 6.1× (214) |  | **0.3×** (10.8) | failed | - | - |  | 1.6× (56.0) | - |
| C9/L1/seq | 45.7 |  |  | 4.6× (208) | **1.0×** (47.3) | **1.0×** (45.8) | **0.6×** (28.0) | 6.0× (275) |  | **1.2×** (56.4) | failed | - | - |  | failed | - |
| C9/L1/multi | 45.7 |  |  | 4.6× (208) | **0.9×** (39.3) | **0.8×** (34.9) | - | 5.3× (241) |  | **1.0×** (47.4) | - | - | - |  | failed | - |
| C9/L2/seq | 682 |  |  | 4.6× (3,116) | **1.4×** (969) | **0.8×** (522) | **0.4×** (280) | 5.2× (3,580) |  | 7.5× (5,128) | failed | - | - |  | failed | - |
| C9/L2/multi | 674 |  |  | 4.0× (2,684) | **0.9×** (624) | **0.7×** (482) | - | wrong |  | **1.3×** (907) | - | - | - |  | failed | - |
| C9/L3/seq | 11,835 |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C9/L3/multi | 11,617 |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C10/tangent-hole | 9.86 |  |  | 7.6× (75.0) | failed | **1.3×** (12.9) | - | 8.8× (86.9) |  | **0.8×** (8.14) | failed | - | - |  | failed | - |
| C10/tangent-boss | 8.43 |  |  | 3.1× (26.5) | **0.2×** (1.54) | **1.4×** (11.5) | **0.8×** (7.15) | 10× (87.9) |  | **0.8×** (6.63) | failed | - | - |  | failed | - |
| C10/cyl+cyl-tangent | 4.66 |  |  | 8.4× (39.1) | **0.0×** (0.15) | **1.5×** (6.82) | **0.8×** (3.94) | 12× (57.3) |  | 2.2× (10.0) | failed | - | - |  | failed | - |
| C10/cyl-cyl-inner-tangent | 7.26 |  |  | 5.4× (39.5) | failed | **0.5×** (3.78) | - | 4.9× (35.3) |  | wrong | failed | - | - |  | over 20 s | - |
| C10/coincident-wall | 3.43 |  |  | 8.2× (28.2) | **0.6×** (1.98) | 4.4× (15.0) | 2.1× (7.22) | 18× (61.1) |  | 3.1× (10.7) | failed | - | - |  | failed | - |
| C10/same-hole-again | 0.34 |  |  | 42× (14.0) | 0.18 | 30× (9.97) | 14× (4.86) | 190× (63.7) |  | 22× (7.52) | failed | - | - |  | failed | - |
| C11/fillet-box12 | no function |  |  | 108 | 40.4 | 30.5 | wrong | 489 |  | 72.1 | - | - | - |  | - | - |
| C11/bracket-fillet1 | no function |  |  | 66.8 | 9.55 | 32.0 | 18.3 | 202 |  | 44.6 | - | - | - |  | - | - |
| C11/bracket-fillet2 | no function |  |  | 121 | 21.3 | failed | failed | 329 |  | 69.7 | - | - | - |  | - | - |
| C11/chamfer-box12 | no function |  |  | 177 | 38.7 | - | 17.4 | 351 |  | failed | - | - | - |  | - | - |
| C12 | no function |  |  | 31.2 | 2.53 | 58.2 | 8.89 | 137 |  | 7.80 | - | - | - |  | - | - |
| C13/slab-box | 14.2 |  |  | - | over 20 s | - | - | - |  | 33× (467) | - | - | - |  | - | - |
| C13/slab-slab | 31.9 |  |  | - | - | - | - | - |  | wrong | - | - | - |  | - | - |
| C13/slab+slab | 49.6 |  |  | - | - | - | - | - |  | wrong | - | - | - |  | - | - |
| C13/slab*slab | 29.7 |  |  | - | - | - | - | - |  | wrong | - | - | - |  | - | - |
| C14/gap/1e-9 | 6.54 |  |  | 4.5× (29.8) | **0.8×** (5.32) | 2.3× (15.1) | **1.4×** (8.89) | 13× (86.2) |  | 2.0× (12.8) | **1.2×** (7.98) | - | - |  | failed | - |
| C14/overlap/1e-9 | 6.54 |  |  | 4.5× (29.7) | **0.9×** (5.87) | 2.3× (15.1) | **1.4×** (8.89) | 13× (86.2) |  | 1.9× (12.5) | failed | - | - |  | failed | - |
| C14/step/1e-9 | 6.44 |  |  | 2.7× (17.6) | **1.0×** (6.42) | 2.5× (16.4) | **1.4×** (8.86) | 6.7× (43.5) |  | **1.5×** (9.38) | failed | - | - |  | failed | - |
| C14/gap/1e-7 | 6.55 |  |  | 8.3× (54.1) | failed | 2.4× (15.9) | **1.4×** (8.89) | 13× (86.2) |  | **1.2×** (7.93) | **1.2×** (7.98) | - | - |  | failed | - |
| C14/overlap/1e-7 | 6.54 |  |  | 8.3× (54.2) | **0.9×** (5.87) | 2.4× (15.4) | **1.4×** (8.89) | 13× (86.2) |  | **1.3×** (8.81) | failed | - | - |  | failed | - |
| C14/step/1e-7 | 6.43 |  |  | 3.7× (23.5) | failed | 2.7× (17.2) | **1.4×** (8.86) | 8.3× (53.4) |  | 1.5× (9.86) | failed | - | - |  | failed | - |
| C14/gap/1e-5 | 6.02 |  |  | 4.2× (25.4) | **0.0×** (0.22) | 2.5× (15.1) | failed | 20× (121) |  | 2.2× (13.5) | **1.3×** (7.98) | - | - |  | failed | - |
| C14/overlap/1e-5 | 10.2 |  |  | 3.8× (38.9) | **0.6×** (6.41) | **1.5×** (15.1) | **0.9×** (8.89) | 8.4× (86.2) |  | **1.3×** (13.5) | **1.2×** (12.5) | - | - |  | failed | - |
| C14/step/1e-5 | 8.96 |  |  | 3.5× (31.5) | **1.3×** (11.5) | 1.9× (16.9) | failed | 5.8× (52.1) |  | 7.3× (65.6) | failed | - | - |  | failed | - |
| C14/gap/1e-3 | 6.02 |  |  | 4.2× (25.4) | **0.4×** (2.30) | 2.6× (16.0) | **1.5×** (8.86) | 20× (121) |  | 2.2× (13.2) | **1.3×** (7.98) | - | - |  | failed | - |
| C14/overlap/1e-3 | 10.2 |  |  | 3.8× (39.0) | **0.6×** (6.41) | **1.5×** (15.1) | **0.9×** (8.89) | 8.4× (85.6) |  | **1.2×** (12.2) | **1.3×** (13.4) | - | - |  | failed | - |
| C14/step/1e-3 | 8.96 |  |  | 3.5× (31.5) | **1.3×** (11.5) | 1.9× (17.0) | **1.0×** (9.30) | 6.8× (61.1) |  | **1.1×** (10.1) | failed | - | - |  | failed | - |
| C15/plate32 | 3,883 |  |  |  |  |  |  |  |  | **1.0×** (3,883) |  |  |  |  |  |  |
| C15/ball | 202 |  |  | 1.6× (320) | **1.0×** (208) | 1.6× (320) | **0.7×** (152) | wrong |  | 4.1× (822) | failed | - | - |  | - | - |
| C15/ring | 292 |  |  | **1.1×** (315) | **0.8×** (231) | **1.1×** (328) | **1.1×** (318) | wrong |  | 3.0× (889) | failed | - | - |  | - | - |
| C15/slab | 221 |  |  | - | - | - | - | - |  | 4.3× (957) | - | - | - |  | - | - |
| C15/rounded-block | no function |  |  | 84.0 | 81.0 | 98.3 | 592 | wrong |  | 209 | - | - | - |  | - | - |
| C15/bracket | no function |  |  | 44.2 | 39.6 | failed | failed | wrong |  | 117 | - | - | - |  | - | - |
| C16/mass/plate32 | 0.000 |  |  |  |  |  |  |  |  | 0.000 |  |  |  |  |  |  |
| C16/mass/bracket | no function |  |  | 0.000 | 0.000 | failed | failed | 0.000 |  | 0.000 | - | - | - |  | - | - |
| C16/points/plate10 | 0.000 |  |  |  |  |  |  |  |  | 0.000 |  |  |  |  |  |  |
| C16/rays/plate10 | 0.000 |  |  |  |  |  |  |  |  | 0.000 |  |  |  |  |  |  |
| C16/points/ring | 0.000 |  |  |  |  |  |  |  |  | 0.000 |  |  |  |  |  |  |
| C16/rays/ring | 0.000 |  |  |  |  |  |  |  |  | 0.000 |  |  |  |  |  |  |
| C16/points/bracket | no function |  |  |  |  |  |  |  |  | 0.000 |  |  |  |  |  |  |
| C16/rays/bracket | no function |  |  |  |  |  |  |  |  | 0.000 |  |  |  |  |  |  |
| C17/export | 0.000 |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C17/import | 3,675 |  |  |  |  |  |  |  |  | **0.4×** (1,331) |  |  |  |  |  |  |
| C19/boxes | 0.000 |  |  | 0.000 | 0.000 | - | - | - |  | 0.000 | - | - | - |  | - | - |
| C19/boxes/again | 0.000 |  |  | 0.000 | 0.000 | - | - | - |  | 0.000 | - | - | - |  | - | - |
| C19/rods | 0.000 |  |  | 0.000 | 0.000 | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/rods/again | 0.000 |  |  | 0.000 | 0.000 | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/rings | 0.000 |  |  | 0.000 | 0.000 | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/rings/again | 0.000 |  |  | 0.000 | 0.000 | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/cone-ring | 0.000 |  |  | 0.000 | 0.000 | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/cone-ring/again | 0.000 |  |  | 0.000 | 0.000 | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/slab-ball | 0.000 |  |  | - | - | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/slab-ball/again | 0.010 |  |  | - | - | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/slab-ring | 0.010 |  |  | - | - | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/slab-ring/again | 0.000 |  |  | - | - | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/slab-slab | 0.010 |  |  | - | - | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/slab-slab/again | 0.000 |  |  | - | - | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/plate10-pin | 0.14 |  |  | 0.000 | over 20 s | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/plate10-pin/again | 0.14 |  |  | 0.000 | over 20 s | - | - | - |  | wrong | - | - | - |  | - | - |
| C19/plate10-plate10 | 0.15 |  |  |  |  |  |  |  |  | 0.000 |  |  |  |  |  |  |
| C19/plate10-plate10/again | 0.15 |  |  | over 20 s | over 20 s | - | - | - |  | 0.000 | - | - | - |  | - | - |
| C19/random | 0.28 |  |  |  |  |  |  |  |  | wrong |  |  |  |  |  |  |
| C20/assembly1000 | 2.45 |  |  |  |  |  |  |  |  | - |  |  |  |  |  |  |
| C21/block-hole | 0.000 |  |  | 0.11 | 1,063,000× (1.06) | - | - | - |  | wrong | - | - | - |  | - | - |
| C21/torus | 0.000 |  |  | 0.000 | 54,072,000× (54.1) | - | - | - |  | wrong | - | - | - |  | - | - |
| C21/plate32 | 0.000 |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C21/plate32-across | 0.000 |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C21/menger2 | 0.31 |  |  | 52× (16.4) | 162× (50.6) | - | - | - |  | 91× (28.3) | - | - | - |  | - | - |
| C21/slab | 0.000 |  |  | - | - | - | - | - |  | 128,204,000× (128) | - | - | - |  | - | - |
| C22/block-hole | 22.6 |  |  | 2.8× (63.5) | **0.4×** (7.99) | - | - | - |  | **0.9×** (20.5) | - | - | - |  | - | - |
| C22/torus | 36.1 |  |  | 17× (628) | 3.3× (119) | - | - | - |  | 2.2× (79.1) | - | - | - |  | - | - |
| C22/plate32 | 2,743 |  |  |  |  |  |  |  |  | 1.8× (4,982) |  |  |  |  |  |  |
| C22/plate32-across | 544 |  |  |  |  |  |  |  |  | **0.7×** (405) |  |  |  |  |  |  |
| C22/menger2 | 489 |  |  | 5.1× (2,513) | **1.0×** (467) | - | - | - |  | 2.5× (1,209) | - | - | - |  | - | - |
| C22/slab | 46.3 |  |  | - | - | - | - | - |  | 6.1× (280) | - | - | - |  | - | - |
| C23/H50/build | 146 |  |  | 7.7× (1,125) | over 20 s | **1.4×** (212) | over 20 s | 7.4× (1,086) |  | 20× (2,910) | failed | - | - |  | over 20 s | - |
| C23/H50/change | 137 |  |  | 7.9× (1,081) | over 20 s | 1.5× (212) | over 20 s | 8.0× (1,086) |  | 21× (2,907) | failed | - | over 30 s |  | over 20 s | - |
| C23/H100/build | 291 |  |  | 8.0× (2,326) | over 20 s | **1.2×** (360) | over 20 s | 7.5× (2,189) |  | 40× (11,574) | failed | - | - |  | over 20 s | - |
| C23/H100/change | 281 |  |  | 8.1× (2,282) | over 20 s | **1.3×** (360) | over 20 s | over 20 s |  | 41× (11,570) | failed | - | - |  | over 20 s | - |
| C23/H200/build | 581 |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C23/H200/change | 571 |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C24/place | 131 |  |  |  |  |  |  |  |  | 147× (19,225) |  |  |  |  |  |  |
| C24/mass | 0.000 |  |  |  |  |  |  |  |  | 0.000 |  |  |  |  |  |  |
| C25/field-box | 15.2 |  |  | 14× (218) | - | - | - | - |  | 26× (401) | - | - | - |  | - | - |
| C25/field-field | 38.2 |  |  | 12× (450) | - | - | - | - |  | wrong | - | - | - |  | - | - |
| C25/field+field | 53.7 |  |  | 8.5× (455) | - | - | - | - |  | 84× (4,481) | - | - | - |  | - | - |
| C26/grid3 | 13.5 |  |  | 2.3× (30.5) | 22× (291) | 3.7× (49.5) | - | 5.5× (74.5) |  | 10× (141) | - | - | - |  | failed | - |
| C26/grid7x4x4 | failed |  |  | 33.2 | over 20 s | 168 | - | 74.5 |  | 12.2 | - | - | - |  | - | - |
| C26/grid6 | 10.9 |  |  | 3.6× (39.3) | over 20 s | 23× (247) | - | 6.8× (74.5) |  | over 30 s | - | - | - |  | - | - |
| C26/grid10 | failed |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C26/wall6 | 36.1 |  |  | 3.6× (129) | 6.9× (248) | 3.1× (111) | - | 16× (561) |  | **0.7×** (26.4) | - | - | - |  | - | - |
| C26/wall20 | 107 |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C27/read/bracket-5 | 20.2 |  |  | 3.3× (67.5) | **1.0×** (20.7) | **0.5×** (10.2) | - | - |  | **0.6×** (12.1) | - | - | - |  | - | - |
| C27/cut/bracket-5 | 4.62 |  |  | 22× (101) | **0.4×** (1.75) | 3.5× (16.1) | - | - |  | 2.8× (13.0) | - | - | - |  | - | - |
| C27/read/bracket-6 | 23.0 |  |  | 2.9× (67.5) | **0.9×** (21.6) | **0.4×** (10.2) | - | - |  | **0.5×** (12.5) | - | - | - |  | - | - |
| C27/cut/bracket-6 | 4.62 |  |  | 22× (101) | **0.4×** (1.75) | 3.5× (16.1) | - | - |  | 2.3× (10.5) | - | - | - |  | - | - |
| C27/read/wavy-5 | 105 |  |  | **1.3×** (139) | over 20 s | **0.8×** (80.4) | - | - |  | **0.5×** (57.1) | - | - | - |  | - | - |
| C27/cut/wavy-5 | 12.0 |  |  | 16× (188) | over 20 s | 3.3× (39.0) | - | - |  | 110× (1,314) | - | - | - |  | - | - |
| C27/read/wavy-6 | 105 |  |  | **1.3×** (139) | over 20 s | **0.8×** (80.4) | - | - |  | **0.6×** (59.0) | - | - | - |  | - | - |
| C27/cut/wavy-6 | 12.0 |  |  | 16× (187) | over 20 s | 3.3× (39.0) | - | - |  | 110× (1,314) | - | - | - |  | - | - |
| C28/crossing | 1.67 |  |  | - | - | - | - | - |  | wrong | - | - | - |  | - | - |
| C28/roof | 1.62 |  |  | - | - | - | - | - |  | wrong | - | - | - |  | - | - |

## Memory of a result once the solids that it came from are gone

The first column is Heartwood in kB. The others are factors, with kB in brackets.

| Case | Heartwood | OpenCASCADE 8.0.1 | Manifold 4.0.0 | springrep 2.6.1 | arris 0.15.0 | cad-kernel 0.42.1 | anvil-brep 0.2.0 | SMLib (smlib-rs) | keel 0.1 (f8b68bb) | brepkit 4.12.12 | truck (32d7780) | CGAL 6.2.1 corefinement | CGAL 6.2.1 Nef polyhedra | geogram 1.10.2 | Cherchi et al. (7bd6c26) | SISL 4.7 (3eab298) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| C1 | not run |  |  |  |  |  |  |  |  |  | over 20 s | - | - |  | 25.3 | - |
| C2 | not run |  |  |  |  |  |  |  |  |  |  | - | - |  | 0.97 | - |
| C3 | not run |  |  |  |  |  |  |  |  |  | failed | - | - |  | wrong | - |
| C4/N4/seq | not run |  |  |  |  |  |  |  |  |  | over 20 s | - | - |  | over 20 s | - |
| C4/N4/multi | not run |  |  |  |  |  | - |  |  |  | - | - | - |  |  | - |
| C4/N10/seq | not run |  |  |  | over 20 s |  | over 20 s |  |  |  | failed | - | - |  | over 20 s | - |
| C4/N10/multi | not run |  |  |  | over 20 s | over 20 s | - |  |  |  | - | - | - |  | - | - |
| C4/N32/seq | not run |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C6/common | not run |  |  |  |  |  |  |  |  |  | failed | - | - |  | over 20 s | - |
| C6/fuse | not run |  |  |  |  |  |  |  |  |  | failed | - | - |  | over 20 s | - |
| C7 | not run |  |  |  |  |  |  |  |  |  |  | - | - |  | over 20 s | - |
| C8/sphere-box | not run |  |  |  |  |  |  |  |  |  | failed | - | - |  | 346 | - |
| C8/sphere+sphere | not run |  |  |  |  |  |  |  |  |  | failed | - | - |  | wrong | - |
| C8/cone-cylinder | not run |  |  |  | over 20 s |  |  |  |  |  |  | - | - |  | over 20 s | - |
| C8/torus-box | not run |  |  |  |  |  |  |  |  |  | failed | - | - |  | 602 | - |
| C8/torus*cylinder | not run |  |  |  |  |  |  |  |  |  | failed | - | - |  | 56.0 | - |
| C9/L1/seq | not run |  |  |  |  |  |  |  |  |  | failed | - | - |  | failed | - |
| C9/L1/multi | not run |  |  |  |  |  | - |  |  |  | - | - | - |  | failed | - |
| C9/L2/seq | not run |  |  |  |  |  |  |  |  |  | failed | - | - |  | failed | - |
| C9/L2/multi | not run |  |  |  |  |  | - |  |  |  | - | - | - |  | failed | - |
| C9/L3/seq | not run |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C9/L3/multi | not run |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C10/tangent-hole | not run |  |  |  | failed |  | - |  |  |  | failed | - | - |  | failed | - |
| C10/tangent-boss | not run |  |  |  |  |  |  |  |  |  | failed | - | - |  | failed | - |
| C10/cyl+cyl-tangent | not run |  |  |  |  |  |  |  |  |  | failed | - | - |  | failed | - |
| C10/cyl-cyl-inner-tangent | not run |  |  |  | failed |  | - |  |  |  | failed | - | - |  | over 20 s | - |
| C10/coincident-wall | not run |  |  |  |  |  |  |  |  |  | failed | - | - |  |  | - |
| C10/same-hole-again | not run |  |  |  |  |  |  |  |  |  | failed | - | - |  |  | - |
| C11/fillet-box12 | no function |  |  |  |  |  |  |  |  |  | - | - | - |  | - | - |
| C11/bracket-fillet1 | no function |  |  |  |  |  |  |  |  |  | - | - | - |  | - | - |
| C11/bracket-fillet2 | no function |  |  |  |  | failed | failed |  |  |  | - | - | - |  | - | - |
| C11/chamfer-box12 | no function |  |  |  |  | - |  |  |  | failed | - | - | - |  | - | - |
| C12 | no function |  |  |  |  |  |  |  |  |  | - | - | - |  | - | - |
| C13/slab-box | not run |  |  | - | over 20 s | - | - | - |  |  | - | - | - |  | - | - |
| C13/slab-slab | not run |  |  | - | - | - | - | - |  |  | - | - | - |  | - | - |
| C13/slab+slab | not run |  |  | - | - | - | - | - |  |  | - | - | - |  | - | - |
| C13/slab*slab | not run |  |  | - | - | - | - | - |  |  | - | - | - |  | - | - |
| C14/gap/1e-9 | not run |  |  |  |  |  |  |  |  |  |  | - | - |  | failed | - |
| C14/overlap/1e-9 | not run |  |  |  |  |  |  |  |  |  | failed | - | - |  | failed | - |
| C14/step/1e-9 | not run |  |  |  |  |  |  |  |  |  | failed | - | - |  | failed | - |
| C14/gap/1e-7 | not run |  |  |  | failed |  |  |  |  |  |  | - | - |  | failed | - |
| C14/overlap/1e-7 | not run |  |  |  |  |  |  |  |  |  | failed | - | - |  | failed | - |
| C14/step/1e-7 | not run |  |  |  | failed |  |  |  |  |  | failed | - | - |  | failed | - |
| C14/gap/1e-5 | not run |  |  |  |  |  | failed |  |  |  |  | - | - |  | failed | - |
| C14/overlap/1e-5 | not run |  |  |  |  |  |  |  |  |  |  | - | - |  | failed | - |
| C14/step/1e-5 | not run |  |  |  |  |  | failed |  |  |  | failed | - | - |  | failed | - |
| C14/gap/1e-3 | not run |  |  |  |  |  |  |  |  |  |  | - | - |  | failed | - |
| C14/overlap/1e-3 | not run |  |  |  |  |  |  |  |  |  |  | - | - |  | failed | - |
| C14/step/1e-3 | not run |  |  |  |  |  |  |  |  |  | failed | - | - |  | failed | - |
| C15/ball | not run |  |  |  |  |  |  |  |  |  | failed | - | - |  | - | - |
| C15/ring | not run |  |  |  |  |  |  |  |  |  | failed | - | - |  | - | - |
| C15/slab | not run |  |  | - | - | - | - | - |  |  | - | - | - |  | - | - |
| C15/rounded-block | no function |  |  |  |  |  |  |  |  |  | - | - | - |  | - | - |
| C15/bracket | no function |  |  |  |  | failed | failed |  |  |  | - | - | - |  | - | - |
| C16/mass/bracket | no function |  |  |  |  | failed | failed |  |  |  | - | - | - |  | - | - |
| C16/points/bracket | no function |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/bracket | no function |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C19/boxes | not run |  |  |  |  | - | - | - |  |  | - | - | - |  | - | - |
| C19/boxes/again | not run |  |  |  |  | - | - | - |  |  | - | - | - |  | - | - |
| C19/rods | not run |  |  |  |  | - | - | - |  |  | - | - | - |  | - | - |
| C19/rods/again | not run |  |  |  |  | - | - | - |  |  | - | - | - |  | - | - |
| C19/rings | not run |  |  |  |  | - | - | - |  |  | - | - | - |  | - | - |
| C19/rings/again | not run |  |  |  |  | - | - | - |  |  | - | - | - |  | - | - |
| C19/cone-ring | not run |  |  |  |  | - | - | - |  |  | - | - | - |  | - | - |
| C19/cone-ring/again | not run |  |  |  |  | - | - | - |  |  | - | - | - |  | - | - |
| C19/slab-ball | not run |  |  | - | - | - | - | - |  |  | - | - | - |  | - | - |
| C19/slab-ball/again | not run |  |  | - | - | - | - | - |  |  | - | - | - |  | - | - |
| C19/slab-ring | not run |  |  | - | - | - | - | - |  |  | - | - | - |  | - | - |
| C19/slab-ring/again | not run |  |  | - | - | - | - | - |  |  | - | - | - |  | - | - |
| C19/slab-slab | not run |  |  | - | - | - | - | - |  |  | - | - | - |  | - | - |
| C19/slab-slab/again | not run |  |  | - | - | - | - | - |  |  | - | - | - |  | - | - |
| C19/plate10-pin | not run |  |  |  | over 20 s | - | - | - |  |  | - | - | - |  | - | - |
| C19/plate10-pin/again | not run |  |  |  | over 20 s | - | - | - |  |  | - | - | - |  | - | - |
| C19/plate10-plate10/again | not run |  |  |  | over 20 s | - | - | - |  |  | - | - | - |  | - | - |
| C20/assembly1000 | not run |  |  |  |  |  |  |  |  | - |  |  |  |  |  |  |
| C21/block-hole | not run |  |  |  |  | - | - | - |  |  | - | - | - |  | - | - |
| C21/torus | not run |  |  |  |  | - | - | - |  |  | - | - | - |  | - | - |
| C21/plate32 | not run |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C21/menger2 | not run |  |  |  |  | - | - | - |  |  | - | - | - |  | - | - |
| C21/slab | not run |  |  | - | - | - | - | - |  |  | - | - | - |  | - | - |
| C22/block-hole | not run |  |  |  |  | - | - | - |  |  | - | - | - |  | - | - |
| C22/torus | not run |  |  |  |  | - | - | - |  |  | - | - | - |  | - | - |
| C22/menger2 | not run |  |  |  |  | - | - | - |  |  | - | - | - |  | - | - |
| C22/slab | not run |  |  | - | - | - | - | - |  |  | - | - | - |  | - | - |
| C23/H50/build | not run |  |  |  | over 20 s |  |  |  |  |  | failed | - | - |  | over 20 s | - |
| C23/H50/change | not run |  |  |  | over 20 s |  |  |  |  |  | failed | - | over 30 s |  | over 20 s | - |
| C23/H100/build | not run |  |  |  | over 20 s |  | over 20 s |  |  |  | failed | - | - |  | over 20 s | - |
| C23/H100/change | not run |  |  |  | over 20 s |  | over 20 s |  |  |  | failed | - | - |  | over 20 s | - |
| C23/H200/build | not run |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C23/H200/change | not run |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C25/field-box | not run |  |  |  | - | - | - | - |  |  | - | - | - |  | - | - |
| C25/field-field | not run |  |  |  | - | - | - | - |  |  | - | - | - |  | - | - |
| C25/field+field | not run |  |  |  | - | - | - | - |  |  | - | - | - |  | - | - |
| C26/grid3 | not run |  |  |  |  |  | - |  |  |  | - | - | - |  | failed | - |
| C26/grid7x4x4 | failed |  |  |  | over 20 s |  | - |  |  |  | - | - | - |  | - | - |
| C26/grid6 | not run |  |  |  | over 20 s |  | - |  |  | over 30 s | - | - | - |  | - | - |
| C26/grid10 | failed |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C26/wall6 | not run |  |  |  |  |  | - |  |  |  | - | - | - |  | - | - |
| C26/wall20 | not run |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |
| C27/read/bracket-5 | not run |  |  |  |  |  | - | - |  |  | - | - | - |  | - | - |
| C27/cut/bracket-5 | not run |  |  |  |  |  | - | - |  |  | - | - | - |  | - | - |
| C27/read/bracket-6 | not run |  |  |  |  |  | - | - |  |  | - | - | - |  | - | - |
| C27/cut/bracket-6 | not run |  |  |  |  |  | - | - |  |  | - | - | - |  | - | - |
| C27/read/wavy-5 | not run |  |  |  |  |  | - | - |  |  | - | - | - |  | - | - |
| C27/cut/wavy-5 | not run |  |  |  |  |  | - | - |  |  | - | - | - |  | - | - |
| C27/read/wavy-6 | not run |  |  |  |  |  | - | - |  |  | - | - | - |  | - | - |
| C27/cut/wavy-6 | not run |  |  |  |  |  | - | - |  |  | - | - | - |  | - | - |
| C28/crossing | not run |  |  | - | - | - | - | - |  |  | - | - | - |  | - | - |
| C28/roof | not run |  |  | - | - | - | - | - |  |  | - | - | - |  | - | - |

