# Heartwood and the others

**Some of these numbers come from quick runs on a busy machine. They only show where to look.**

Windows 11, 12 threads. During 2776 of 3661 timings other programs kept more than one core busy.

## The goal, case by case

A case counts when Heartwood and at least one other kernel get it right. The closest of the others decides.
The second line of each measure leaves out the kernels that work on triangles.

| Measure | Others | Cases | At least 1.5 times ahead | Ahead by less | Behind |
|---|---|---:|---:|---:|---:|
| Processor time on one thread, least of the runs | all | 115 | 105 | 5 | 5 |
| Processor time on one thread, least of the runs | with exact surfaces | 114 | 108 | 2 | 4 |
| Time on the wall with as many threads as the kernel likes, least of the runs | all | 116 | 103 | 7 | 6 |
| Time on the wall with as many threads as the kernel likes, least of the runs | with exact surfaces | 114 | 108 | 2 | 4 |
| Memory by which the process grows at its peak, on one thread | all | 108 | 93 | 1 | 14 |
| Memory by which the process grows at its peak, on one thread | with exact surfaces | 108 | 97 | 4 | 7 |
| Memory that a result adds while the solids that it came from are still there | all | 85 | 17 | 10 | 58 |
| Memory that a result adds while the solids that it came from are still there | with exact surfaces | 85 | 18 | 13 | 54 |
| Memory of a result once the solids that it came from are gone | all | 83 | 20 | 5 | 58 |
| Memory of a result once the solids that it came from are gone | with exact surfaces | 83 | 22 | 5 | 56 |

## Where Heartwood needs more than two thirds of another kernel

### Processor time on one thread, least of the runs

| Case | Heartwood in ms | The others, with ms in brackets |
|---|---:|---|
| C21/menger2 | 0.48 | brepkit 4.12.12 0.22× (0.10) |
| C14/step/1e-7 | 0.20 | Manifold 4.0.0 0.86× (0.17) |
| C1 | 0.033 | remus 2026.2.2 0.92× (0.031) |
| C27/read/wavy-5 | 2.28 | brepkit 4.12.12 0.98× (2.22) |
| C27/read/wavy-6 | 2.37 | brepkit 4.12.12 0.98× (2.33) |
| C14/gap/1e-7 | 0.061 | Cherchi et al. (7bd6c26) 1.19× (0.073), CGAL 6.2.1 corefinement 1.29× (0.079) |
| C14/gap/1e-9 | 0.060 | Cherchi et al. (7bd6c26) 1.26× (0.076), CGAL 6.2.1 corefinement 1.34× (0.081) |
| C25/field-field | 4.19 | next.BREP 0.40.0 1.28× (5.36) |
| C3 | 0.078 | Manifold 4.0.0 1.31× (0.10) |
| C25/field+field | 4.36 | next.BREP 0.40.0 1.36× (5.91) |

### Time on the wall with as many threads as the kernel likes, least of the runs

| Case | Heartwood in ms | The others, with ms in brackets |
|---|---:|---|
| C21/menger2 | 0.47 | brepkit 4.12.12 0.24× (0.12) |
| C9/L3/seq | 212 | Manifold 4.0.0 0.82× (173) |
| C14/step/1e-7 | 0.20 | Manifold 4.0.0 0.92× (0.18) |
| C1 | 0.038 | remus 2026.2.2 0.97× (0.037) |
| C27/read/wavy-5 | 2.24 | brepkit 4.12.12 0.98× (2.19) |
| C27/read/wavy-6 | 2.32 | brepkit 4.12.12 0.99× (2.29) |
| C26/grid3 | 1.78 | Cherchi et al. (7bd6c26) 1.09× (1.95) |
| C25/field+field | 4.28 | next.BREP 0.40.0 1.20× (5.12) |
| C14/gap/1e-7 | 0.067 | Cherchi et al. (7bd6c26) 1.25× (0.084), CGAL 6.2.1 corefinement 1.34× (0.090) |
| C25/field-field | 4.11 | next.BREP 0.40.0 1.26× (5.19) |
| C14/gap/1e-9 | 0.066 | Cherchi et al. (7bd6c26) 1.31× (0.086), CGAL 6.2.1 corefinement 1.39× (0.092) |
| C9/L2/seq | 8.48 | Manifold 4.0.0 1.43× (12.1) |
| C3 | 0.077 | Manifold 4.0.0 1.46× (0.11) |

### Memory by which the process grows at its peak, on one thread

| Case | Heartwood in MB | The others, with MB in brackets |
|---|---:|---|
| C16/rays/ring | 11.3 | brepkit 4.12.12 0.00× (0.000), OpenCASCADE 8.0.1 0.02× (0.27) |
| C24/place | 0.41 | OpenCASCADE 8.0.1 0.00× (0.000) |
| C16/rays/plate10 | 19.2 | brepkit 4.12.12 0.01× (0.20) |
| C16/points/ring | 4.11 | brepkit 4.12.12 0.02× (0.074), OpenCASCADE 8.0.1 0.03× (0.14) |
| C21/menger2 | 0.52 | brepkit 4.12.12 0.03× (0.016), OpenCASCADE 8.0.1 1.32× (0.68) |
| C16/points/plate10 | 3.76 | brepkit 4.12.12 0.07× (0.27) |
| C26/grid3 | 0.97 | geogram 1.10.2 0.13× (0.13), Cherchi et al. (7bd6c26) 0.24× (0.23), Manifold 4.0.0 0.35× (0.34), CGAL 6.2.1 Nef polyhedra 0.88× (0.86) |
| C20/assembly1000 | 1.88 | OpenCASCADE 8.0.1 0.19× (0.35) |
| C9/L2/seq | 2.45 | Manifold 4.0.0 0.36× (0.87), geogram 1.10.2 0.58× (1.41), anvil-brep 0.2.0 1.06× (2.60) |
| C26/wall6 | 1.18 | Manifold 4.0.0 0.39× (0.46), CGAL 6.2.1 Nef polyhedra 0.79× (0.93) |
| C22/menger2 | 1.25 | Manifold 4.0.0 0.45× (0.56), OpenCASCADE 8.0.1 1.04× (1.30), arris 0.15.0 1.48× (1.85) |
| C26/grid7x4x4 | 1.99 | Manifold 4.0.0 0.47× (0.93) |
| C9/L2/multi | 2.97 | Manifold 4.0.0 0.53× (1.58), geogram 1.10.2 0.81× (2.41), arris 0.15.0 1.44× (4.29) |
| C26/grid6 | 2.87 | Manifold 4.0.0 0.57× (1.63) |
| C15/ball | 1.00 | anvil-brep 0.2.0 1.22× (1.22) |

### Memory that a result adds while the solids that it came from are still there

| Case | Heartwood in kB | The others, with kB in brackets |
|---|---:|---|
| C15/plate32 | 3,884 | OpenCASCADE 8.0.1 0.00× (0.000), brepkit 4.12.12 1.00× (3,883) |
| C20/assembly1000 | 13.7 | OpenCASCADE 8.0.1 0.00× (0.000) |
| C15/ring | 292 | OpenCASCADE 8.0.1 0.00× (0.008), arris 0.15.0 0.79× (231), springrep 2.6.1 1.08× (315), anvil-brep 0.2.0 1.09× (318), cad-kernel 0.42.1 1.13× (329), next.BREP 0.40.0 1.17× (342) |
| C15/slab | 221 | OpenCASCADE 8.0.1 0.00× (0.008) |
| C15/ball | 202 | OpenCASCADE 8.0.1 0.00× (0.008), anvil-brep 0.2.0 0.75× (152), next.BREP 0.40.0 1.00× (202), arris 0.15.0 1.03× (208) |
| C10/cyl+cyl-tangent | 10.4 | arris 0.15.0 0.02× (0.25), OpenCASCADE 8.0.1 0.35× (3.67), anvil-brep 0.2.0 0.39× (4.03), cad-kernel 0.42.1 0.67× (6.92), brepkit 4.12.12 0.75× (7.80), remus 2026.2.2 0.78× (8.09) |
| C14/gap/1e-3 | 6.23 | OpenCASCADE 8.0.1 0.03× (0.22), Cherchi et al. (7bd6c26) 0.12× (0.73), libigl 2.6.3 0.17× (1.03), arris 0.15.0 0.38× (2.40), CGAL 6.2.1 corefinement 0.49× (3.06), Manifold 4.0.0 1.04× (6.45), truck (32d7780) 1.30× (8.07), anvil-brep 0.2.0 1.44× (8.96) |
| C14/gap/1e-5 | 6.23 | OpenCASCADE 8.0.1 0.03× (0.22), Cherchi et al. (7bd6c26) 0.12× (0.73), libigl 2.6.3 0.17× (1.03), arris 0.15.0 0.38× (2.40), CGAL 6.2.1 corefinement 0.49× (3.07), Manifold 4.0.0 1.04× (6.45), truck (32d7780) 1.30× (8.07) |
| C2 | 17.6 | Cherchi et al. (7bd6c26) 0.05× (0.97), libigl 2.6.3 0.08× (1.42), CGAL 6.2.1 corefinement 0.23× (4.12), arris 0.15.0 0.42× (7.40), Manifold 4.0.0 0.51× (8.90), anvil-brep 0.2.0 0.54× (9.44), OpenCASCADE 8.0.1 0.63× (11.0), geogram 1.10.2 0.70× (12.4), truck (32d7780) 0.74× (13.0), brepkit 4.12.12 0.75× (13.2), cad-kernel 0.42.1 0.97× (17.0), vcad-kernel 0.10.0 1.05× (18.4), monstertruck 0.4.3 1.47× (25.9) |
| C9/L1/multi | 45.9 | Cherchi et al. (7bd6c26) 0.09× (4.18), Manifold 4.0.0 0.46× (21.1), cad-kernel 0.42.1 0.78× (35.9), arris 0.15.0 0.85× (39.0), brepkit 4.12.12 1.11× (50.8), OpenCASCADE 8.0.1 1.19× (54.8), geogram 1.10.2 1.20× (55.0) |
| C9/L2/multi | 674 | Cherchi et al. (7bd6c26) 0.10× (64.5), Manifold 4.0.0 0.41× (274), cad-kernel 0.42.1 0.72× (482), arris 0.15.0 0.94× (632), brepkit 4.12.12 1.14× (770), OpenCASCADE 8.0.1 1.25× (843), geogram 1.10.2 1.28× (863) |
| C14/overlap/1e-5 | 10.4 | Cherchi et al. (7bd6c26) 0.10× (1.06), libigl 2.6.3 0.15× (1.55), CGAL 6.2.1 corefinement 0.40× (4.12), arris 0.15.0 0.62× (6.50), Manifold 4.0.0 0.69× (7.20), OpenCASCADE 8.0.1 0.76× (7.91), anvil-brep 0.2.0 0.86× (8.98), brepkit 4.12.12 1.18× (12.3), truck (32d7780) 1.21× (12.6), geogram 1.10.2 1.36× (14.2), cad-kernel 0.42.1 1.45× (15.2) |
| C14/overlap/1e-3 | 10.4 | Cherchi et al. (7bd6c26) 0.10× (1.06), libigl 2.6.3 0.15× (1.55), CGAL 6.2.1 corefinement 0.40× (4.12), arris 0.15.0 0.62× (6.50), Manifold 4.0.0 0.69× (7.20), OpenCASCADE 8.0.1 0.76× (7.91), anvil-brep 0.2.0 0.86× (8.98), brepkit 4.12.12 1.18× (12.3), truck (32d7780) 1.29× (13.5), geogram 1.10.2 1.36× (14.2), cad-kernel 0.42.1 1.45× (15.2) |
| C14/gap/1e-9 | 6.75 | Cherchi et al. (7bd6c26) 0.11× (0.73), libigl 2.6.3 0.15× (1.03), OpenCASCADE 8.0.1 0.19× (1.29), CGAL 6.2.1 corefinement 0.45× (3.06), arris 0.15.0 0.88× (5.96), Manifold 4.0.0 1.07× (7.20), truck (32d7780) 1.20× (8.07), anvil-brep 0.2.0 1.33× (8.98), geogram 1.10.2 1.42× (9.59) |
| C14/gap/1e-7 | 6.75 | Cherchi et al. (7bd6c26) 0.11× (0.73), libigl 2.6.3 0.15× (1.03), OpenCASCADE 8.0.1 0.19× (1.29), CGAL 6.2.1 corefinement 0.45× (3.06), Manifold 4.0.0 1.07× (7.20), truck (32d7780) 1.20× (8.07), anvil-brep 0.2.0 1.33× (8.98), geogram 1.10.2 1.42× (9.59) |
| C14/step/1e-7 | 9.15 | Cherchi et al. (7bd6c26) 0.15× (1.35), libigl 2.6.3 0.22× (2.00), Manifold 4.0.0 0.42× (3.81), CGAL 6.2.1 corefinement 0.58× (5.33), anvil-brep 0.2.0 0.98× (8.96), vcad-kernel 0.10.0 1.12× (10.2), OpenCASCADE 8.0.1 1.30× (11.9), brepkit 4.12.12 1.36× (12.5) |
| C14/step/1e-5 | 9.15 | Cherchi et al. (7bd6c26) 0.15× (1.35), libigl 2.6.3 0.22× (2.00), CGAL 6.2.1 corefinement 0.58× (5.33), Manifold 4.0.0 0.60× (5.50), vcad-kernel 0.10.0 1.26× (11.6), arris 0.15.0 1.26× (11.6), OpenCASCADE 8.0.1 1.48× (13.5) |
| C3 | 8.59 | libigl 2.6.3 0.15× (1.27), CGAL 6.2.1 corefinement 0.45× (3.87), OpenCASCADE 8.0.1 0.48× (4.15), arris 0.15.0 0.62× (5.29), Manifold 4.0.0 0.84× (7.20), anvil-brep 0.2.0 1.05× (8.99), geogram 1.10.2 1.42× (12.2) |
| C14/overlap/1e-7 | 6.75 | Cherchi et al. (7bd6c26) 0.16× (1.06), OpenCASCADE 8.0.1 0.19× (1.29), libigl 2.6.3 0.23× (1.55), CGAL 6.2.1 corefinement 0.61× (4.12), arris 0.15.0 0.88× (5.96), Manifold 4.0.0 1.07× (7.20), anvil-brep 0.2.0 1.33× (8.98) |
| C14/overlap/1e-9 | 6.75 | Cherchi et al. (7bd6c26) 0.16× (1.06), OpenCASCADE 8.0.1 0.19× (1.29), libigl 2.6.3 0.23× (1.55), CGAL 6.2.1 corefinement 0.61× (4.12), arris 0.15.0 0.89× (5.97), Manifold 4.0.0 1.07× (7.20), anvil-brep 0.2.0 1.33× (8.98) |
| C14/step/1e-3 | 9.15 | Cherchi et al. (7bd6c26) 0.16× (1.45), libigl 2.6.3 0.23× (2.15), Manifold 4.0.0 0.60× (5.50), CGAL 6.2.1 corefinement 0.63× (5.72), anvil-brep 0.2.0 1.03× (9.39), arris 0.15.0 1.26× (11.6), brepkit 4.12.12 1.37× (12.5), OpenCASCADE 8.0.1 1.48× (13.5) |
| C9/L1/seq | 45.9 | libigl 2.6.3 0.17× (7.84), Manifold 4.0.0 0.46× (21.1), anvil-brep 0.2.0 0.61× (28.0), geogram 1.10.2 0.75× (34.2), cad-kernel 0.42.1 1.01× (46.5), arris 0.15.0 1.02× (46.9), OpenCASCADE 8.0.1 1.22× (55.8) |
| C14/step/1e-9 | 6.63 | Cherchi et al. (7bd6c26) 0.18× (1.21), libigl 2.6.3 0.27× (1.79), Manifold 4.0.0 0.57× (3.81), CGAL 6.2.1 corefinement 0.63× (4.21), anvil-brep 0.2.0 1.35× (8.96) |
| C26/grid3 | 13.7 | Cherchi et al. (7bd6c26) 0.19× (2.58) |
| C10/tangent-boss | 8.63 | arris 0.15.0 0.21× (1.83), OpenCASCADE 8.0.1 0.49× (4.27), brepkit 4.12.12 0.78× (6.72), anvil-brep 0.2.0 0.84× (7.24), cad-kernel 0.42.1 1.34× (11.6) |
| C9/L2/seq | 682 | libigl 2.6.3 0.27× (184), geogram 1.10.2 0.35× (241), Manifold 4.0.0 0.39× (268), anvil-brep 0.2.0 0.41× (280), cad-kernel 0.42.1 0.77× (522), OpenCASCADE 8.0.1 1.27× (864), arris 0.15.0 1.38× (940) |
| C6/common | 10.5 | brepkit 4.12.12 0.32× (3.34), anvil-brep 0.2.0 0.44× (4.62), cad-kernel 0.42.1 0.71× (7.44), arris 0.15.0 0.92× (9.71), remus 2026.2.2 1.29× (13.6), springrep 2.6.1 1.43× (15.1) |
| C8/torus-box | 6.75 | brepkit 4.12.12 0.32× (2.18), anvil-brep 0.2.0 0.37× (2.52), OpenCASCADE 8.0.1 0.38× (2.58), cad-kernel 0.42.1 0.45× (3.06), arris 0.15.0 0.53× (3.54) |
| C10/cyl-cyl-inner-tangent | 8.83 | OpenCASCADE 8.0.1 0.34× (3.03), cad-kernel 0.42.1 0.47× (4.11) |
| C8/torus*cylinder | 35.4 | brepkit 4.12.12 0.36× (12.7), arris 0.15.0 0.62× (22.1), OpenCASCADE 8.0.1 1.04× (36.7) |
| C17/import | 3,679 | brepkit 4.12.12 0.36× (1,331), OpenCASCADE 8.0.1 0.78× (2,868) |
| C27/cut/bracket-6 | 4.82 | arris 0.15.0 0.39× (1.87), OpenCASCADE 8.0.1 0.91× (4.38) |
| C27/cut/bracket-5 | 4.82 | arris 0.15.0 0.40× (1.91), OpenCASCADE 8.0.1 0.91× (4.38) |
| C8/sphere-box | 8.23 | anvil-brep 0.2.0 0.41× (3.34), arris 0.15.0 0.44× (3.66), brepkit 4.12.12 0.54× (4.41), cad-kernel 0.42.1 0.76× (6.28), OpenCASCADE 8.0.1 0.77× (6.30) |
| C27/read/bracket-6 | 25.4 | cad-kernel 0.42.1 0.43× (10.9), brepkit 4.12.12 0.51× (13.1), arris 0.15.0 0.84× (21.4), OpenCASCADE 8.0.1 0.91× (23.1) |
| C27/read/bracket-5 | 25.4 | cad-kernel 0.42.1 0.43× (10.9), brepkit 4.12.12 0.51× (13.1), arris 0.15.0 0.85× (21.6), OpenCASCADE 8.0.1 0.91× (23.1) |
| C6/fuse | 11.0 | anvil-brep 0.2.0 0.44× (4.91), brepkit 4.12.12 0.61× (6.69), cad-kernel 0.42.1 0.82× (9.02), arris 0.15.0 0.92× (10.1) |
| C8/sphere+sphere | 5.20 | anvil-brep 0.2.0 0.48× (2.51), brepkit 4.12.12 0.64× (3.30), cad-kernel 0.42.1 1.12× (5.85), remus 2026.2.2 1.23× (6.38) |
| C1 | 4.67 | arris 0.15.0 0.52× (2.45), OpenCASCADE 8.0.1 0.85× (3.99), anvil-brep 0.2.0 1.06× (4.96), brepkit 4.12.12 1.42× (6.66) |
| C22/block-hole | 22.8 | arris 0.15.0 0.54× (12.4), OpenCASCADE 8.0.1 0.65× (14.9), brepkit 4.12.12 1.11× (25.2) |
| C27/read/wavy-6 | 108 | brepkit 4.12.12 0.56× (60.1), OpenCASCADE 8.0.1 0.73× (78.5), cad-kernel 0.42.1 0.76× (81.8), springrep 2.6.1 1.29× (139) |
| C27/read/wavy-5 | 108 | brepkit 4.12.12 0.56× (60.1), OpenCASCADE 8.0.1 0.73× (78.5), cad-kernel 0.42.1 0.76× (82.6), springrep 2.6.1 1.29× (140) |
| C22/menger2 | 489 | OpenCASCADE 8.0.1 0.56× (276), Manifold 4.0.0 0.75× (369), arris 0.15.0 0.97× (475), brepkit 4.12.12 0.97× (475) |
| C4/N4/seq | 33.2 | anvil-brep 0.2.0 0.58× (19.2), cad-kernel 0.42.1 1.09× (36.2), OpenCASCADE 8.0.1 1.35× (44.8) |
| C7 | 23.1 | arris 0.15.0 0.72× (16.6), brepkit 4.12.12 0.75× (17.3), remus 2026.2.2 0.92× (21.2), OpenCASCADE 8.0.1 1.21× (28.0) |
| C22/plate32-across | 544 | brepkit 4.12.12 0.74× (405), OpenCASCADE 8.0.1 0.90× (490) |
| C24/place | 131 | OpenCASCADE 8.0.1 0.83× (108) |
| C4/N10/multi | 197 | brepkit 4.12.12 0.87× (172), cad-kernel 0.42.1 0.94× (186), OpenCASCADE 8.0.1 1.39× (273) |
| C10/tangent-hole | 10.1 | OpenCASCADE 8.0.1 0.89× (8.99), brepkit 4.12.12 1.02× (10.2), cad-kernel 0.42.1 1.23× (12.4) |
| C4/N32/multi | 1,991 | brepkit 4.12.12 0.94× (1,868), OpenCASCADE 8.0.1 1.40× (2,787) |
| C22/plate32 | 2,743 | OpenCASCADE 8.0.1 0.96× (2,633) |
| C22/slab | 46.5 | OpenCASCADE 8.0.1 0.97× (44.8) |
| C13/slab+slab | 49.8 | OpenCASCADE 8.0.1 0.97× (48.2) |
| C10/coincident-wall | 3.64 | arris 0.15.0 0.97× (3.54), OpenCASCADE 8.0.1 1.26× (4.59) |
| C23/H50/change | 137 | OpenCASCADE 8.0.1 0.98× (134) |
| C4/N4/multi | 33.2 | brepkit 4.12.12 0.98× (32.5), arris 0.15.0 1.00× (33.1), cad-kernel 0.42.1 1.06× (35.4), OpenCASCADE 8.0.1 1.35× (44.8) |
| C4/N10/seq | 197 | cad-kernel 0.42.1 0.98× (192), OpenCASCADE 8.0.1 1.39× (273) |
| C23/H50/build | 147 | OpenCASCADE 8.0.1 0.98× (145), cad-kernel 0.42.1 1.44× (212) |
| C8/cone-cylinder | 12.2 | arris 0.15.0 1.00× (12.3), brepkit 4.12.12 1.19× (14.6) |
| C23/H100/change | 283 | OpenCASCADE 8.0.1 1.00× (283), cad-kernel 0.42.1 1.27× (360) |
| C23/H100/build | 292 | OpenCASCADE 8.0.1 1.01× (294), cad-kernel 0.42.1 1.23× (360) |
| C25/field+field | 53.9 | OpenCASCADE 8.0.1 1.02× (55.0) |
| C22/torus | 36.3 | OpenCASCADE 8.0.1 1.04× (37.6) |
| C27/cut/wavy-6 | 12.2 | OpenCASCADE 8.0.1 1.12× (13.6) |
| C27/cut/wavy-5 | 12.2 | OpenCASCADE 8.0.1 1.12× (13.6) |
| C23/H200/build | 581 | OpenCASCADE 8.0.1 1.14× (661) |
| C25/field-field | 38.4 | OpenCASCADE 8.0.1 1.45× (55.8) |
| C13/slab-slab | 32.1 | OpenCASCADE 8.0.1 1.48× (47.5) |

### Memory of a result once the solids that it came from are gone

| Case | Heartwood in kB | The others, with kB in brackets |
|---|---:|---|
| C14/gap/1e-3 | 20.8 | Cherchi et al. (7bd6c26) 0.03× (0.73), libigl 2.6.3 0.05× (0.96), CGAL 6.2.1 corefinement 0.15× (3.06), Manifold 4.0.0 0.31× (6.39), truck (32d7780) 0.39× (8.08), anvil-brep 0.2.0 0.43× (8.96), geogram 1.10.2 0.46× (9.59), vcad-kernel 0.10.0 0.50× (10.4), brepkit 4.12.12 0.72× (15.0), cad-kernel 0.42.1 0.72× (15.0), monstertruck 0.4.3 0.78× (16.3), OpenCASCADE 8.0.1 1.14× (23.6) |
| C14/gap/1e-5 | 20.8 | Cherchi et al. (7bd6c26) 0.03× (0.73), libigl 2.6.3 0.05× (0.96), CGAL 6.2.1 corefinement 0.15× (3.06), Manifold 4.0.0 0.31× (6.39), truck (32d7780) 0.39× (8.08), geogram 1.10.2 0.46× (9.59), vcad-kernel 0.10.0 0.50× (10.4), brepkit 4.12.12 0.72× (15.0), cad-kernel 0.42.1 0.72× (15.1), monstertruck 0.4.3 0.78× (16.3), OpenCASCADE 8.0.1 1.14× (23.6) |
| C14/gap/1e-7 | 20.2 | Cherchi et al. (7bd6c26) 0.04× (0.73), libigl 2.6.3 0.05× (0.96), CGAL 6.2.1 corefinement 0.15× (3.06), Manifold 4.0.0 0.35× (7.14), truck (32d7780) 0.40× (8.08), anvil-brep 0.2.0 0.45× (8.98), geogram 1.10.2 0.48× (9.59), brepkit 4.12.12 0.74× (15.0), cad-kernel 0.42.1 0.75× (15.2), monstertruck 0.4.3 0.81× (16.3), vcad-kernel 0.10.0 0.91× (18.3), OpenCASCADE 8.0.1 1.18× (23.9) |
| C14/gap/1e-9 | 20.2 | Cherchi et al. (7bd6c26) 0.04× (0.73), libigl 2.6.3 0.05× (0.96), CGAL 6.2.1 corefinement 0.15× (3.06), Manifold 4.0.0 0.35× (7.14), truck (32d7780) 0.40× (8.08), anvil-brep 0.2.0 0.45× (8.98), geogram 1.10.2 0.48× (9.59), brepkit 4.12.12 0.74× (15.0), cad-kernel 0.42.1 0.75× (15.2), monstertruck 0.4.3 0.81× (16.3), vcad-kernel 0.10.0 0.91× (18.3), OpenCASCADE 8.0.1 1.18× (23.9) |
| C2 | 24.0 | Cherchi et al. (7bd6c26) 0.04× (0.97), libigl 2.6.3 0.06× (1.32), CGAL 6.2.1 corefinement 0.17× (4.12), Manifold 4.0.0 0.37× (8.84), anvil-brep 0.2.0 0.39× (9.44), geogram 1.10.2 0.51× (12.4), truck (32d7780) 0.54× (13.0), cad-kernel 0.42.1 0.71× (17.2), vcad-kernel 0.10.0 0.77× (18.4), monstertruck 0.4.3 1.08× (25.9), brepkit 4.12.12 1.18× (28.3), OpenCASCADE 8.0.1 1.19× (28.6) |
| C14/overlap/1e-9 | 20.2 | Cherchi et al. (7bd6c26) 0.05× (1.06), libigl 2.6.3 0.06× (1.12), CGAL 6.2.1 corefinement 0.20× (4.12), Manifold 4.0.0 0.35× (7.14), anvil-brep 0.2.0 0.45× (8.98), geogram 1.10.2 0.70× (14.2), brepkit 4.12.12 0.74× (15.0), cad-kernel 0.42.1 0.76× (15.2), vcad-kernel 0.10.0 0.91× (18.3), monstertruck 0.4.3 1.02× (20.6), OpenCASCADE 8.0.1 1.18× (23.9) |
| C14/overlap/1e-5 | 20.2 | Cherchi et al. (7bd6c26) 0.05× (1.06), libigl 2.6.3 0.06× (1.22), CGAL 6.2.1 corefinement 0.20× (4.12), Manifold 4.0.0 0.35× (7.14), anvil-brep 0.2.0 0.45× (8.98), truck (32d7780) 0.63× (12.6), geogram 1.10.2 0.70× (14.2), brepkit 4.12.12 0.74× (15.0), cad-kernel 0.42.1 0.76× (15.4), vcad-kernel 0.10.0 0.91× (18.4), monstertruck 0.4.3 1.03× (20.7), OpenCASCADE 8.0.1 1.16× (23.5) |
| C14/overlap/1e-7 | 20.2 | Cherchi et al. (7bd6c26) 0.05× (1.06), libigl 2.6.3 0.06× (1.22), CGAL 6.2.1 corefinement 0.20× (4.12), Manifold 4.0.0 0.35× (7.14), anvil-brep 0.2.0 0.45× (8.98), geogram 1.10.2 0.70× (14.2), brepkit 4.12.12 0.74× (15.0), cad-kernel 0.42.1 0.75× (15.2), vcad-kernel 0.10.0 0.91× (18.3), monstertruck 0.4.3 1.02× (20.6), OpenCASCADE 8.0.1 1.18× (23.9) |
| C14/overlap/1e-3 | 20.2 | Cherchi et al. (7bd6c26) 0.05× (1.06), libigl 2.6.3 0.07× (1.34), CGAL 6.2.1 corefinement 0.20× (4.12), Manifold 4.0.0 0.35× (7.14), anvil-brep 0.2.0 0.45× (8.98), truck (32d7780) 0.67× (13.5), geogram 1.10.2 0.70× (14.2), brepkit 4.12.12 0.74× (15.0), cad-kernel 0.42.1 0.76× (15.4), vcad-kernel 0.10.0 0.91× (18.4), monstertruck 0.4.3 1.03× (20.7), OpenCASCADE 8.0.1 1.16× (23.5) |
| C3 | 15.4 | libigl 2.6.3 0.08× (1.19), CGAL 6.2.1 corefinement 0.25× (3.87), Manifold 4.0.0 0.46× (7.14), anvil-brep 0.2.0 0.58× (8.99), geogram 1.10.2 0.79× (12.2), brepkit 4.12.12 0.98× (15.1), cad-kernel 0.42.1 1.01× (15.5), vcad-kernel 0.10.0 1.09× (16.8) |
| C9/L1/multi | 51.9 | Cherchi et al. (7bd6c26) 0.08× (4.18), Manifold 4.0.0 0.41× (21.1), cad-kernel 0.42.1 0.68× (35.3), geogram 1.10.2 1.06× (55.0), brepkit 4.12.12 1.13× (58.8), OpenCASCADE 8.0.1 1.29× (67.2) |
| C9/L2/multi | 680 | Cherchi et al. (7bd6c26) 0.09× (64.5), Manifold 4.0.0 0.40× (274), cad-kernel 0.42.1 0.71× (482), geogram 1.10.2 1.27× (863), OpenCASCADE 8.0.1 1.30× (882), brepkit 4.12.12 1.49× (1,017) |
| C14/step/1e-7 | 13.7 | Cherchi et al. (7bd6c26) 0.10× (1.35), libigl 2.6.3 0.13× (1.75), Manifold 4.0.0 0.27× (3.75), CGAL 6.2.1 corefinement 0.39× (5.33), anvil-brep 0.2.0 0.65× (8.96), vcad-kernel 0.10.0 0.75× (10.2), brepkit 4.12.12 1.10× (15.1), cad-kernel 0.42.1 1.19× (16.3), geogram 1.10.2 1.43× (19.6) |
| C14/step/1e-5 | 13.7 | Cherchi et al. (7bd6c26) 0.10× (1.35), libigl 2.6.3 0.13× (1.75), CGAL 6.2.1 corefinement 0.39× (5.33), Manifold 4.0.0 0.40× (5.44), vcad-kernel 0.10.0 0.84× (11.6), cad-kernel 0.42.1 1.26× (17.2), geogram 1.10.2 1.43× (19.6) |
| C14/step/1e-3 | 13.7 | Cherchi et al. (7bd6c26) 0.11× (1.45), libigl 2.6.3 0.14× (1.85), Manifold 4.0.0 0.40× (5.44), CGAL 6.2.1 corefinement 0.42× (5.72), anvil-brep 0.2.0 0.68× (9.39), vcad-kernel 0.10.0 1.23× (16.8), cad-kernel 0.42.1 1.24× (17.0), geogram 1.10.2 1.44× (19.7) |
| C14/step/1e-9 | 10.1 | Cherchi et al. (7bd6c26) 0.12× (1.21), libigl 2.6.3 0.16× (1.57), Manifold 4.0.0 0.37× (3.75), CGAL 6.2.1 corefinement 0.42× (4.21), anvil-brep 0.2.0 0.89× (8.96), vcad-kernel 0.10.0 1.02× (10.2) |
| C9/L1/seq | 51.9 | libigl 2.6.3 0.15× (7.84), Manifold 4.0.0 0.41× (21.1), anvil-brep 0.2.0 0.54× (28.0), geogram 1.10.2 0.66× (34.2), cad-kernel 0.42.1 0.89× (46.1), brepkit 4.12.12 1.30× (67.7), OpenCASCADE 8.0.1 1.31× (68.2) |
| C26/grid3 | 13.8 | Cherchi et al. (7bd6c26) 0.19× (2.58) |
| C6/fuse | 15.7 | anvil-brep 0.2.0 0.31× (4.91), cad-kernel 0.42.1 0.55× (8.68), brepkit 4.12.12 0.73× (11.4), arris 0.15.0 1.12× (17.5), OpenCASCADE 8.0.1 1.44× (22.5) |
| C13/slab+slab | 232 | OpenCASCADE 8.0.1 0.34× (79.6) |
| C10/same-hole-again | 13.6 | anvil-brep 0.2.0 0.36× (4.96), cad-kernel 0.42.1 0.66× (9.01), OpenCASCADE 8.0.1 1.15× (15.6) |
| C8/torus-box | 6.86 | anvil-brep 0.2.0 0.37× (2.52), cad-kernel 0.42.1 0.48× (3.30), OpenCASCADE 8.0.1 0.59× (4.08) |
| C10/cyl+cyl-tangent | 10.9 | anvil-brep 0.2.0 0.37× (4.03), cad-kernel 0.42.1 0.66× (7.18), OpenCASCADE 8.0.1 0.85× (9.22), remus 2026.2.2 0.99× (10.8), arris 0.15.0 1.02× (11.0), brepkit 4.12.12 1.15× (12.5) |
| C22/menger2 | 948 | Manifold 4.0.0 0.39× (368), OpenCASCADE 8.0.1 1.10× (1,047), brepkit 4.12.12 1.23× (1,167) |
| C9/L2/seq | 688 | Manifold 4.0.0 0.39× (268), anvil-brep 0.2.0 0.41× (280), cad-kernel 0.42.1 0.76× (522), OpenCASCADE 8.0.1 1.31× (902) |
| C27/read/bracket-6 | 25.4 | brepkit 4.12.12 0.39× (9.99), cad-kernel 0.42.1 0.41× (10.5), arris 0.15.0 0.86× (21.8), OpenCASCADE 8.0.1 0.91× (23.1) |
| C27/read/bracket-5 | 25.4 | brepkit 4.12.12 0.39× (9.99), cad-kernel 0.42.1 0.41× (10.5), OpenCASCADE 8.0.1 0.91× (23.1), arris 0.15.0 0.92× (23.5) |
| C8/sphere-box | 8.31 | anvil-brep 0.2.0 0.40× (3.34), cad-kernel 0.42.1 0.76× (6.29), OpenCASCADE 8.0.1 1.00× (8.31), brepkit 4.12.12 1.12× (9.33) |
| C25/field-box | 114 | next.BREP 0.40.0 0.42× (47.7), OpenCASCADE 8.0.1 0.80× (91.5) |
| C8/torus*cylinder | 35.4 | brepkit 4.12.12 0.43× (15.1), arris 0.15.0 0.84× (29.7), OpenCASCADE 8.0.1 1.05× (37.3) |
| C1 | 11.5 | anvil-brep 0.2.0 0.43× (4.96), cad-kernel 0.42.1 0.77× (8.87), OpenCASCADE 8.0.1 1.29× (14.9) |
| C13/slab-slab | 156 | OpenCASCADE 8.0.1 0.43× (67.4) |
| C6/common | 10.5 | anvil-brep 0.2.0 0.44× (4.62), cad-kernel 0.42.1 0.67× (7.08), brepkit 4.12.12 0.89× (9.39), remus 2026.2.2 1.38× (14.6), springrep 2.6.1 1.43× (15.1) |
| C22/slab | 126 | OpenCASCADE 8.0.1 0.47× (58.7) |
| C10/cyl-cyl-inner-tangent | 9.30 | cad-kernel 0.42.1 0.47× (4.36), OpenCASCADE 8.0.1 0.69× (6.42) |
| C8/sphere+sphere | 5.32 | anvil-brep 0.2.0 0.47× (2.51), brepkit 4.12.12 1.09× (5.78), cad-kernel 0.42.1 1.11× (5.88) |
| C4/N4/seq | 40.0 | anvil-brep 0.2.0 0.48× (19.2), cad-kernel 0.42.1 0.85× (34.1), OpenCASCADE 8.0.1 1.50× (59.9) |
| C13/slab*slab | 114 | OpenCASCADE 8.0.1 0.48× (55.1) |
| C25/field-field | 221 | OpenCASCADE 8.0.1 0.49× (108), next.BREP 0.40.0 0.65× (145) |
| C10/tangent-boss | 13.7 | anvil-brep 0.2.0 0.53× (7.24), cad-kernel 0.42.1 0.85× (11.6), OpenCASCADE 8.0.1 1.23× (16.8), brepkit 4.12.12 1.36× (18.7), libigl 2.6.3 1.39× (19.1) |
| C13/slab-box | 95.7 | OpenCASCADE 8.0.1 0.53× (50.8) |
| C27/read/wavy-5 | 108 | brepkit 4.12.12 0.56× (60.3), OpenCASCADE 8.0.1 0.73× (78.5), cad-kernel 0.42.1 0.75× (80.7), springrep 2.6.1 1.29× (140) |
| C27/read/wavy-6 | 108 | brepkit 4.12.12 0.56× (60.3), OpenCASCADE 8.0.1 0.73× (78.5), cad-kernel 0.42.1 0.75× (80.8), springrep 2.6.1 1.29× (139) |
| C25/field+field | 245 | OpenCASCADE 8.0.1 0.58× (144), next.BREP 0.40.0 0.60× (147) |
| C10/coincident-wall | 12.0 | anvil-brep 0.2.0 0.61× (7.31), cad-kernel 0.42.1 1.18× (14.2) |
| C27/cut/bracket-6 | 26.4 | cad-kernel 0.42.1 0.62× (16.4), brepkit 4.12.12 0.66× (17.5), OpenCASCADE 8.0.1 1.05× (27.7), arris 0.15.0 1.11× (29.4) |
| C27/cut/bracket-5 | 26.4 | cad-kernel 0.42.1 0.62× (16.4), brepkit 4.12.12 0.66× (17.5), OpenCASCADE 8.0.1 1.05× (27.7), arris 0.15.0 1.16× (30.8) |
| C7 | 27.8 | brepkit 4.12.12 0.68× (18.9), arris 0.15.0 0.85× (23.6), remus 2026.2.2 0.85× (23.7), OpenCASCADE 8.0.1 1.20× (33.4) |
| C27/cut/wavy-6 | 134 | OpenCASCADE 8.0.1 0.68× (91.6), cad-kernel 0.42.1 0.83× (112) |
| C27/cut/wavy-5 | 134 | OpenCASCADE 8.0.1 0.68× (91.6), cad-kernel 0.42.1 0.83× (112) |
| C15/ball | 202 | anvil-brep 0.2.0 0.75× (152), next.BREP 0.40.0 1.00× (202), arris 0.15.0 1.13× (229) |
| C24/place | 171 | OpenCASCADE 8.0.1 0.87× (149) |
| C15/ring | 292 | arris 0.15.0 0.87× (254), springrep 2.6.1 1.08× (315), anvil-brep 0.2.0 1.09× (318), OpenCASCADE 8.0.1 1.10× (321), cad-kernel 0.42.1 1.12× (328), next.BREP 0.40.0 1.17× (343) |
| C4/N4/multi | 40.1 | cad-kernel 0.42.1 0.88× (35.4), OpenCASCADE 8.0.1 1.49× (59.9) |
| C22/block-hole | 28.3 | OpenCASCADE 8.0.1 0.89× (25.2), brepkit 4.12.12 1.06× (30.0), arris 0.15.0 1.20× (34.1) |
| C10/tangent-hole | 13.3 | cad-kernel 0.42.1 0.94× (12.5), brepkit 4.12.12 1.25× (16.6), OpenCASCADE 8.0.1 1.40× (18.6) |
| C4/N10/seq | 203 | cad-kernel 0.42.1 0.95× (192) |
| C23/H100/build | 373 | cad-kernel 0.42.1 0.96× (360), OpenCASCADE 8.0.1 1.47× (548) |
| C22/torus | 36.4 | OpenCASCADE 8.0.1 1.05× (38.3) |
| C23/H50/build | 191 | cad-kernel 0.42.1 1.11× (212), OpenCASCADE 8.0.1 1.44× (276) |
| C23/H50/change | 191 | cad-kernel 0.42.1 1.11× (212), OpenCASCADE 8.0.1 1.44× (276) |
| C8/cone-cylinder | 14.4 | arris 0.15.0 1.35× (19.5), brepkit 4.12.12 1.42× (20.5) |
| C26/wall6 | 52.8 | Manifold 4.0.0 1.38× (73.1) |

## Each kernel in one line

The median of its factors against Heartwood, over the cases that both get right, with the number of cases in brackets. More than 1 means that Heartwood needs less.

| Kernel | Processor time | Time on the wall | Memory at the peak | Memory a result adds | Memory of a result alone |
|---|---:|---:|---:|---:|---:|
| OpenCASCADE 8.0.1 | 56× (111) | 52× (112) | 18× (92) | 1.0× (84) | 1.2× (72) |
| Manifold 4.0.0 | 24× (69) | 21× (74) | 28× (31) | 10× (48) | 7.5× (44) |
| springrep 2.6.1 | 34× (81) | 114× (81) | 12× (53) | 4.5× (62) | 3.4× (58) |
| next.BREP 0.40.0 | 23× (64) | 27× (64) | 24× (61) | 4.5× (62) | 2.8× (60) |
| SolidCraft 0.69.1 (solidcore) | 180× (51) | 210× (51) | 33× (51) | 22× (51) | 13× (41) |
| arris 0.15.0 | 177× (52) | 342× (52) | 142× (40) | 0.9× (43) | 2.1× (51) |
| cad-kernel 0.42.1 | 20× (55) | 22× (55) | 8.7× (24) | 1.5× (55) | 0.8× (51) |
| anvil-brep 0.2.0 | 31× (30) | 105× (30) | 9.3× (10) | 1.0× (30) | 0.4× (30) |
| SMLib (smlib-rs) | 29× (41) | 128× (41) | 12× (33) | 8.3× (41) | 5.4× (38) |
| remus 2026.2.2 | 27× (40) | 29× (40) | 19× (30) | 3.9× (40) | 3.8× (40) |
| keel 0.1 (f8b68bb) | 68× (21) | 148× (21) | 47× (7) | 6.2× (21) | 2.4× (20) |
| brepkit 4.12.12 | 30× (84) | 70× (84) | 9.5× (58) | 1.8× (71) | 1.5× (64) |
| vcad-kernel 0.10.0 | 14× (25) | 13× (25) | 51× (11) | 2.7× (25) | 1.1× (25) |
| truck (32d7780) | 16× (7) | 28× (7) |  | 1.2× (7) | 0.4× (7) |
| monstertruck 0.4.3 | 6.6× (12) | 6.0× (12) | 110× (3) | 2.6× (12) | 1.0× (12) |
| CGAL 6.2.1 corefinement | 72× (28) | 65× (28) | 129× (14) | 2.5× (28) | 0.4× (27) |
| CGAL 6.2.1 Nef polyhedra | 81× (35) | 249× (35) | 16× (32) | 25× (35) | 12× (31) |
| geogram 1.10.2 | 68× (35) | 219× (35) | 71× (19) | 2.7× (35) | 1.4× (29) |
| Cherchi et al. (7bd6c26) | 38× (28) | 21× (28) | 4,792× (24) | 0.2× (28) | 0.1× (24) |
| libigl 2.6.3 | 528× (31) | 535× (31) | 364× (18) | 0.3× (31) | 0.1× (24) |
| SISL 4.7 (3eab298) | 128× (2) | 259× (2) |  |  |  |
| GoTools 5.0 (084589a) | 1,027× (2) | 1,032× (2) |  |  |  |
| SolveSpace (1afc496) | 67× (31) | 58× (31) | 14× (11) | 17× (31) | 9.0× (29) |

## How many cases each kernel gets right

Any way of running it counts. `invalid` are right volumes that the kernel's own check turns down.

| Kernel | Licence | Right | Wrong | Failed | Too slow | No function | Invalid |
|---|---|---:|---:|---:|---:|---:|---:|
| Heartwood | MIT OR Apache-2.0 | 116 | 0 | 0 | 0 | 10 | 2 |
| OpenCASCADE 8.0.1 | LGPL-2.1 with exception | 122 | 1 | 0 | 2 | 0 | 1 |
| Manifold 4.0.0 | Apache-2.0 | 74 | 0 | 0 | 5 | 47 | 0 |
| springrep 2.6.1 | MIT OR Apache-2.0 | 91 | 0 | 0 | 18 | 15 | 0 |
| next.BREP 0.40.0 | Autodrop3d's own, which asks for all changes back | 71 | 1 | 0 | 0 | 26 | 0 |
| SolidCraft 0.69.1 (solidcore) | Apache-2.0 | 59 | 0 | 0 | 9 | 32 | 2 |
| arris 0.15.0 | MIT OR Apache-2.0 | 60 | 0 | 4 | 16 | 18 | 0 |
| cad-kernel 0.42.1 | MIT OR Apache-2.0 | 59 | 0 | 3 | 0 | 36 | 2 |
| anvil-brep 0.2.0 | MIT OR Apache-2.0 | 34 | 1 | 5 | 5 | 53 | 0 |
| SMLib (smlib-rs) | Apache-2.0 | 47 | 5 | 0 | 3 | 43 | 3 |
| remus 2026.2.2 | Apache-2.0 | 46 | 2 | 11 | 0 | 39 | 1 |
| keel 0.1 (f8b68bb) | GPL-3.0-or-later | 21 | 2 | 21 | 6 | 40 | 0 |
| brepkit 4.12.12 | AGPL-3.0 | 93 | 26 | 1 | 5 | 1 | 4 |
| vcad-kernel 0.10.0 | MIT | 27 | 7 | 0 | 13 | 51 | 5 |
| truck (32d7780) | Apache-2.0 | 7 | 0 | 31 | 1 | 59 | 0 |
| monstertruck 0.4.3 | Apache-2.0 | 12 | 0 | 23 | 4 | 59 | 3 |
| CGAL 6.2.1 corefinement | GPL-3.0-or-later | 28 | 0 | 2 | 8 | 64 | 0 |
| CGAL 6.2.1 Nef polyhedra | GPL-3.0-or-later | 35 | 0 | 0 | 17 | 46 | 0 |
| geogram 1.10.2 | BSD-3-Clause | 35 | 0 | 0 | 6 | 57 | 0 |
| Cherchi et al. (7bd6c26) | MIT | 28 | 3 | 3 | 8 | 60 | 0 |
| libigl 2.6.3 | GPL-3.0 for this part | 31 | 0 | 0 | 6 | 61 | 0 |
| SISL 4.7 (3eab298) | AGPL-3.0 | 2 | 0 | 0 | 0 | 96 | 0 |
| GoTools 5.0 (084589a) | AGPL-3.0 | 2 | 0 | 0 | 0 | 96 | 0 |
| SolveSpace (1afc496) | GPL-3.0-or-later | 31 | 0 | 3 | 3 | 61 | 0 |

The wrong answers, with how far the volume is off:

- OpenCASCADE 8.0.1: C19/random (6e-05)
- next.BREP 0.40.0: C11/chamfer-box12 (8e-04)
- anvil-brep 0.2.0: C11/fillet-box12 (6e-04)
- SMLib (smlib-rs): C9/L2/multi (5e-01), C15/ball (1e+00), C15/ring (1e+00), C15/rounded-block (1e+00), C15/bracket (1e+00)
- remus 2026.2.2: C11/bracket-fillet2 (3e-04), C16/mass/bracket (3e-04)
- keel 0.1 (f8b68bb): C8/torus-box (1e+00), C8/torus*cylinder (8e-01)
- brepkit 4.12.12: C10/cyl-cyl-inner-tangent (2e-03), C13/slab-slab (1e-04), C13/slab+slab (6e-05), C13/slab*slab (5e-02), C19/rods (5e-01), C19/rods/again (5e-01), C19/rings (3e+00), C19/rings/again (3e+00), C19/cone-ring (1e-01), C19/cone-ring/again (1e-01), C19/slab-ball (4e-01), C19/slab-ball/again (4e-01), C19/slab-ring (6e-01), C19/slab-ring/again (6e-01), C19/slab-slab (8e-01), C19/slab-slab/again (8e-01), C19/plate10-pin (8e-02), C19/plate10-pin/again (8e-02), C19/random (1e-01), C25/field-field (2e-05), C28/crossing (1e-01), C28/roof (3e-01), C21/block-hole (9e-05), C21/torus (5e-04), C21/plate32 (6e-04), C21/plate32-across (2e+01)
- vcad-kernel 0.10.0: C6/fuse (1e-02), C8/sphere-box (2e-02), C8/torus-box (1e+00), C8/torus*cylinder (1e-02), C10/tangent-hole (8e-02), C10/tangent-boss (5e-02), C10/cyl-cyl-inner-tangent (2e-01)
- Cherchi et al. (7bd6c26): C10/tangent-boss (5e-02), C8/sphere+sphere (6e-01), C3 (1e-01)

## What Heartwood gets wrong or cannot do

- C11/fillet-box12, C11/bracket-fillet1, C11/bracket-fillet2, C11/chamfer-box12, C12, C15/rounded-block, C15/bracket, C16/mass/bracket, C16/points/bracket, C16/rays/bracket: no function for it yet
- C27/read/bracket-5, C27/cut/bracket-5: its own check says: edge 8 is 4.8e-6 off face 1

## The random pairs of C18

`Rejected` are pairs where the kernel says itself that a result is no good: its own check turns it down, or it has lost its exact faces. `Wrong` are those where the kernel says nothing.

| Kernel | Pairs | Wrong | Rejected | Refused | Median ms | Slowest 1% from | Slowest |
|---|---:|---:|---:|---:|---:|---:|---:|
| Heartwood | 500 | 0 (0.0%) | 0 (0.0%) | 0 (0.0%) | 0.165 | 2.125 | 11.836 |
| OpenCASCADE 8.0.1 | 500 | 1 (0.2%) | 2 (0.4%) | 0 (0.0%) | 13.664 | 214.422 | 512.450 |
| Manifold 4.0.0 | 500 | 0 (0.0%) | 0 (0.0%) | 1 (0.2%) | 8.132 | 308.079 | 770.364 |
| springrep 2.6.1 | 500 | 0 (0.0%) | 0 (0.0%) | 1 (0.2%) | 2.191 | 82.590 | 138.260 |
| next.BREP 0.40.0 | 500 | 0 (0.0%) | 0 (0.0%) | 0 (0.0%) | 1.706 | 24.568 | 302.215 |
| SolidCraft 0.69.1 (solidcore) | 100 | 0 (0.0%) | 0 (0.0%) | 1 (1.0%) | 26.743 | 223.375 | 496.314 |
| arris 0.15.0 | 100 | 0 (0.0%) | 0 (0.0%) | 9 (9.0%) | 19.052 | 326.586 | 354.561 |
| cad-kernel 0.42.1 | 500 | 0 (0.0%) | 3 (0.6%) | 0 (0.0%) | 2.616 | 20.544 | 38.404 |
| anvil-brep 0.2.0 | 500 | 0 (0.0%) | 0 (0.0%) | 15 (3.0%) | 5.094 | 227.307 | 512.133 |
| SMLib (smlib-rs) | 100 | 0 (0.0%) | 2 (2.0%) | 14 (14.0%) | 3.973 | 26.951 | 37.294 |
| remus 2026.2.2 | 100 | 2 (2.0%) | 42 (42.0%) | 8 (8.0%) | 7.305 | 303.338 | 398.828 |
| keel 0.1 (f8b68bb) | 100 | 0 (0.0%) | 37 (37.0%) | 40 (40.0%) | 4.586 | 246.369 | 368.129 |
| brepkit 4.12.12 | 500 | 0 (0.0%) | 81 (16.2%) | 5 (1.0%) | 3.804 | 152.706 | 346.422 |
| vcad-kernel 0.10.0 | 100 | 3 (3.0%) | 55 (55.0%) | 0 (0.0%) | 31.117 | 339.930 | 346.663 |
| truck (32d7780) | 100 | 0 (0.0%) | 0 (0.0%) | 68 (68.0%) | 3.557 | 58.407 | 58.407 |
| monstertruck 0.4.3 | 100 | 9 (9.0%) | 23 (23.0%) | 68 (68.0%) | 5.402 | 68.390 | 68.390 |

## Large cases on more threads

Time on the wall in ms, best way of running each kernel.

| Case | Kernel | 1 | 2 | 4 | all |
|---|---|---:|---:|---:|---:|
| C4/N32/seq | Heartwood | 202 | 342 | 209 | 137 |
| C4/N32/seq | Manifold 4.0.0 |  | 11,796 | 2,356 | 1,679 |
| C4/N32/multi | Heartwood | 23.3 | 79.6 | 30.4 | 15.0 |
| C4/N32/multi | OpenCASCADE 8.0.1 | 1,638 | 3,406 | 2,812 | 1,978 |
| C4/N32/multi | Manifold 4.0.0 | 7,248 | 9,428 | 4,669 | 2,254 |
| C5 | Heartwood | 0.37 | 0.93 | 0.65 | 0.27 |
| C5 | OpenCASCADE 8.0.1 | 221 | 440 | 1,165 | 346 |
| C5 | Manifold 4.0.0 | 692 | 879 | 621 | 233 |
| C9/L3/seq | Heartwood | 245 | 212 | 258 | 265 |
| C9/L3/seq | Manifold 4.0.0 | 852 | 748 | 612 | 173 |
| C9/L3/multi | Heartwood | 161 | 92.6 | 97.6 | 77.1 |
| C9/L3/multi | OpenCASCADE 8.0.1 | 20,129 | 35,566 | 17,339 | 15,306 |
| C9/L3/multi | Manifold 4.0.0 | 538 | 966 | 304 | 161 |
| C15/plate32 | Heartwood | 7.18 | 10.5 | 2.49 | 2.80 |
| C15/plate32 | OpenCASCADE 8.0.1 | 27,409 | 27,982 | 15,673 | 8,760 |
| C16/mass/plate32 | Heartwood | 0.20 | 0.24 | 0.11 | 0.11 |
| C16/mass/plate32 | OpenCASCADE 8.0.1 | 88.6 | 152 | 88.9 | 77.5 |
| C16/mass/plate32 | Manifold 4.0.0 |  |  | 3.87 | 2.68 |
| C16/points/plate10 | Heartwood | 7.28 | 8.46 | 1.98 | 1.55 |
| C16/points/plate10 | OpenCASCADE 8.0.1 | 51,557 |  | 43,509 | 34,544 |
| C16/points/plate10 | Manifold 4.0.0 | 193 | 146 | 46.0 | 25.9 |
| C16/rays/plate10 | Heartwood | 30.8 | 36.4 | 7.59 | 4.85 |
| C16/rays/plate10 | OpenCASCADE 8.0.1 | 31,944 | 33,593 | 33,193 | 14,188 |
| C16/rays/plate10 | Manifold 4.0.0 | 2,911 | 1,682 | 1,384 | 2,107 |
| C16/points/ring | Heartwood | 13.5 | 15.1 | 3.04 | 2.67 |
| C16/points/ring | OpenCASCADE 8.0.1 | 3,200 | 4,399 | 4,615 | 3,199 |
| C16/points/ring | Manifold 4.0.0 | 79.5 | 43.7 | 23.1 | 12.6 |
| C16/rays/ring | Heartwood | 363 | 198 | 51.1 | 33.5 |
| C16/rays/ring | OpenCASCADE 8.0.1 | 742 | 1,325 | 1,140 | 861 |
| C16/rays/ring | Manifold 4.0.0 | 1,457 | 626 | 680 | 1,257 |
| C16/points/bracket | OpenCASCADE 8.0.1 | 8,340 | 21,166 | 9,640 | 8,325 |
| C16/rays/bracket | OpenCASCADE 8.0.1 | 1,795 | 7,839 | 1,926 | 2,142 |
| C17/export | Heartwood | 5.34 | 3.99 | 2.75 | 2.94 |
| C17/export | OpenCASCADE 8.0.1 | 1,647 | 5,665 | 1,434 | 2,297 |
| C17/import | Heartwood | 30.0 | 20.5 | 14.7 | 18.4 |
| C17/import | OpenCASCADE 8.0.1 | 3,736 |  | 7,681 | 5,731 |
| C19/plate10-plate10 | Heartwood | 2.20 | 1.61 | 1.31 | 2.19 |
| C19/plate10-plate10 | OpenCASCADE 8.0.1 | 917 | 3,811 | 4,074 | 1,877 |
| C19/random | Heartwood | 4.74 | 3.11 | 2.97 | 3.95 |
| C20/assembly1000 | Heartwood | 5.18 | 3.13 | 1.16 | 1.41 |
| C20/assembly1000 | OpenCASCADE 8.0.1 | 748 | 1,256 | 2,633 | 899 |
| C21/plate32 | Heartwood | 9.36 | 5.69 | 5.69 | 8.18 |
| C21/plate32 | OpenCASCADE 8.0.1 | 992 | 1,127 | 197 | 181 |
| C21/plate32-across | Heartwood | 2.71 | 2.43 | 1.40 | 1.64 |
| C21/plate32-across | OpenCASCADE 8.0.1 | 415 | 293 | 146 | 109 |
| C22/plate32 | Heartwood | 39.1 | 15.2 | 9.69 | 11.0 |
| C22/plate32 | OpenCASCADE 8.0.1 | 832 |  | 2,079 | 948 |
| C22/plate32 | Manifold 4.0.0 |  | 6,134 | 5,694 | 3,577 |
| C22/plate32-across | Heartwood | 7.84 | 5.16 | 4.09 | 4.52 |
| C22/plate32-across | OpenCASCADE 8.0.1 | 730 |  | 5,397 | 623 |
| C22/plate32-across | Manifold 4.0.0 |  | 2,298 | 580 | 986 |
| C23/H200/build | Heartwood | 17.2 | 15.8 | 9.06 | 9.01 |
| C23/H200/build | OpenCASCADE 8.0.1 | 12,374 |  | 22,827 | 8,693 |
| C23/H200/build | Manifold 4.0.0 |  | 13,791 | 6,146 | 2,925 |
| C23/H200/change | Heartwood | 16.0 | 12.0 | 8.34 | 9.45 |
| C23/H200/change | OpenCASCADE 8.0.1 | 6,237 |  | 15,501 | 6,529 |
| C23/H200/change | Manifold 4.0.0 | 27,348 | 6,756 | 12,165 | 3,613 |
| C24/place | Heartwood | 0.067 | 0.062 | 0.057 | 0.057 |
| C24/place | OpenCASCADE 8.0.1 |  | 0.99 | 0.93 | 0.96 |
| C24/place | Manifold 4.0.0 | 5.17 | 2.81 | 4.85 | 3.20 |
| C24/mass | Heartwood | 0.040 | 0.035 | 0.033 | 0.034 |
| C24/mass | OpenCASCADE 8.0.1 | 3.50 | 2.49 | 2.18 | 2.12 |
| C24/mass | Manifold 4.0.0 | 2,024 | 674 | 734 | 730 |
| C26/grid10 | Heartwood | 138 | 59.6 | 42.3 | 22.1 |
| C26/grid10 | OpenCASCADE 8.0.1 | 5,302 | 20,779 | 10,876 | 5,264 |
| C26/grid10 | Manifold 4.0.0 | 397 | 432 | 153 | 71.7 |
| C26/wall20 | Heartwood | 46.0 | 24.2 | 17.7 | 12.0 |
| C26/wall20 | OpenCASCADE 8.0.1 | 1,243 | 6,512 | 3,108 | 1,066 |
| C26/wall20 | Manifold 4.0.0 | 131 | 125 | 46.0 | 29.7 |
| C26/wall20 | brepkit 4.12.12 | 9,693 |  | 9,279 | 9,644 |

## Processor time on one thread, least of the runs

The first column is Heartwood in ms. The others are factors, with ms in brackets.

| Case | Heartwood | OpenCASCADE 8.0.1 | Manifold 4.0.0 | springrep 2.6.1 | next.BREP 0.40.0 | SolidCraft 0.69.1 (solidcore) | arris 0.15.0 | cad-kernel 0.42.1 | anvil-brep 0.2.0 | SMLib (smlib-rs) | remus 2026.2.2 | keel 0.1 (f8b68bb) | brepkit 4.12.12 | vcad-kernel 0.10.0 | truck (32d7780) | monstertruck 0.4.3 | CGAL 6.2.1 corefinement | CGAL 6.2.1 Nef polyhedra | geogram 1.10.2 | Cherchi et al. (7bd6c26) | libigl 2.6.3 | SISL 4.7 (3eab298) | GoTools 5.0 (084589a) | SolveSpace (1afc496) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| C1 | 0.033 | 50× (1.66) | 52× (1.74), off by 2e-05 | 12× (0.42) | 6.2× (0.21) | 201× (6.71) | 769× (25.7) | 30× (1.01) | 120× (4.01) | 114× (3.80) | **0.9×** (0.031) | 105× (3.50) | 22× (0.73) | 983× (32.8) | failed | 2,899× (96.8) | 1,016× (33.9), off by 2e-05 | 397× (13.3), off by 2e-05 | 5,521× (184), off by 2e-05 | 6,261× (209), off by 2e-05 | 5,581× (186), off by 2e-05 | - | - | 304× (10.1) |
| C2 | 0.072 | 39× (2.82) | 1.6× (0.12) | 12× (0.86) | 13× (0.94) | 53× (3.85) | 7.9× (0.57) | 14× (1.04) | 5.8× (0.41) | 13× (0.95) | 16× (1.14) | 16× (1.15) | 21× (1.48) | 11× (0.78) | 5.8× (0.41) | 6.2× (0.45) | 2.3× (0.17) | 7.0× (0.50) | 21× (1.50) | 7.0× (0.51) | 32× (2.33) | - | - | 2.6× (0.19) |
| C3 | 0.078 | 17× (1.29) | **1.3×** (0.10) | 8.6× (0.67) | 11× (0.83) | 56× (4.36) | 6.8× (0.53) | 13× (1.02) | 2.6× (0.20) | 16× (1.23) | 9.3× (0.73) | 68× (5.28) | 13× (1.00) | 8.8× (0.68) | failed | failed | 3.0× (0.23) | 28× (2.21) | 21× (1.63) | wrong | 45× (3.48) | - | - | 2.4× (0.19) |
| C4/N4/seq | 0.35 | 183× (63.4) | 184× (63.4), off by 2e-04 | 71× (24.6) | 18× (6.24) | 2,338× (808) | over 20 s | 153× (52.9) | 370× (128) | 203× (70.0) | 4.8× (1.67) | 1,680× (580) | 155× (53.5) | 3,143× (1,086) | over 20 s | over 20 s | 6,138× (2,121), off by 2e-04 | over 30 s | over 20 s | over 20 s | over 20 s | - | - | 1,296× (448) |
| C4/N4/multi | 0.29 | 104× (29.8) | 119× (34.2), off by 2e-04 | 13× (3.74) | 23× (6.56) | 296× (84.7) | 876× (251) | 2,164× (620) | - | 409× (117) | 83× (23.7) | 1,823× (522) | 30× (8.62) | - | - | - | - | 19,938× (5,710), off by 2e-04 | 15,266× (4,372), off by 2e-04 | over 20 s | - | - | - | - |
| C4/N10/seq | 3.29 | 481× (1,584) | 142× (465), off by 2e-04 | 178× (584) | 63× (208) | over 20 s | over 20 s | 312× (1,027) | over 20 s | 251× (826) | 16× (52.6) | over 20 s | 347× (1,141) | over 20 s | failed | failed | over 30 s | over 30 s | over 20 s | over 20 s | over 20 s | - | - | over 20 s |
| C4/N10/multi | 1.68 | 84× (141) | 142× (239), off by 2e-04 | 27× (44.6) | 46× (77.7) | 368× (618) | over 20 s | 2,149× (3,614) | - | 666× (1,119) | 294× (495) | over 20 s | 20× (33.5) | - | - | - | - | over 30 s | - | - | - | - | - | - |
| C4/N32/seq | 206 | over 60 s | over 30 s | over 25 s |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C4/N32/multi | 23.8 | 70× (1,657) | 178× (4,237), off by 2e-04 | over 25 s |  |  |  |  |  |  |  |  | 31× (729) |  |  |  |  |  |  |  |  |  |  |  |
| C5 | 0.36 | 617× (224) | 1,460× (529), off by 2e-04 | over 25 s |  |  |  |  |  |  |  |  | 876× (317) |  |  |  |  |  |  |  |  |  |  |  |
| C6/common | 0.080 | 73× (5.83) | 55× (4.35), off by 6e-04 | 24× (1.94) | 120× (9.54) | 209× (16.6) | 2,304× (183) | 12× (0.97) | 86× (6.83) | 265× (21.1) | 97× (7.74) | failed | 67× (5.36) | 2.3× (0.18) | failed | failed | 2,335× (186), off by 6e-04 | 1,450× (115), off by 6e-04 | 5,190× (413), off by 6e-04 | 8,953× (713), off by 6e-04 | 9,915× (789), off by 6e-04 | - | - | 193× (15.4) |
| C6/fuse | 0.084 | 73× (6.09) | 66× (5.49), off by 4e-04 | 25× (2.10) | 121× (10.1) | 196× (16.4) | 2,191× (183) | 12× (1.01) | 81× (6.80) | 270× (22.6) | 94× (7.87) | failed | 69× (5.80) | wrong | failed | failed | 2,112× (177), off by 4e-04 | 1,752× (146), off by 4e-04 | 6,198× (518), off by 4e-04 | 14,824× (1,239), off by 4e-04 | 9,316× (779), off by 4e-04 | - | - | 183× (15.3) |
| C7 | 0.17 | 143× (24.8) | 27× (4.68), off by 4e-04 | 165× (28.7) | 13× (2.28) | 180× (31.2) | 900× (156) | 13× (2.29) | 226× (39.2) | 165× (28.7) | 50× (8.75) | failed | 54× (9.29) | 313× (54.2) | failed | 1,098× (191) | 241× (41.7), off by 4e-04 | 350× (60.8), off by 4e-04 | 2,460× (427), off by 4e-04 | 5,675× (985), off by 4e-04 | 2,889× (501), off by 4e-04 | - | - | 72× (12.6) |
| C8/sphere-box | 0.054 | 43× (2.31) | 112× (5.99), off by 1e-03 | 8.6× (0.46) | 31× (1.66) | 608× (32.7) | 96× (5.16) | 9.6× (0.52) | 31× (1.68) | 32× (1.73) | 83× (4.48) | failed | 44× (2.37) | wrong | failed | failed | 946× (50.8), off by 1e-03 | 12,062× (648), off by 1e-03 | 6,359× (342), off by 1e-03 | 1,623× (87.2), off by 1e-03 | 16,042× (862), off by 1e-03 | - | - | 439× (23.6) |
| C8/sphere+sphere | 0.047 | 161× (7.52) | 286× (13.4), off by 1e-03 | 7.0× (0.33) | 6.0× (0.28) | 1,447× (67.7) | 1,623× (75.9) | 9.7× (0.45) | 52× (2.43) | over 20 s | 230× (10.7) | failed | 76× (3.57) | 73× (3.42) | failed | failed | 2,321× (109), off by 9e-04 | over 30 s | 14,826× (693), off by 9e-04 | wrong | 40,554× (1,896), off by 9e-04 | - | - | 894× (41.8) |
| C8/cone-cylinder | 0.16 | 209× (33.2) | 27× (4.29), off by 4e-04 | 193× (30.6) | 13× (2.05) | 179× (28.4) | 827× (131) | 20× (3.12) | 127× (20.1) | 150× (23.8) | 191× (30.3) | failed | 57× (9.11) | 156× (24.8) | failed | 3,906× (619) | 282× (44.7), off by 4e-04 | 430× (68.2), off by 4e-04 | 2,915× (462), off by 4e-04 | 6,943× (1,101), off by 4e-04 | 3,471× (550), off by 4e-04 | - | - | 108× (17.1) |
| C8/torus-box | 0.040 | 45× (1.81) | 514× (20.5), off by 8e-04 | 13× (0.52) | 40× (1.60) | 2,099× (83.8) | 170× (6.79) | 14× (0.54) | 105× (4.18) | over 20 s | 66× (2.63) | wrong | 54× (2.17) | wrong | failed | failed | 2,381× (95.0), off by 8e-04 | 37,526× (1,497), off by 8e-04 | 16,503× (659), off by 8e-04 | 9,032× (360), off by 8e-04 | 54,022× (2,156), off by 8e-04 | - | - | 602× (24.0) |
| C8/torus*cylinder | 0.47 | 64× (29.8) | 17× (8.17), off by 6e-04 | 74× (34.8) | 5.4× (2.55) | 126× (59.3) | 344× (161) | 10× (4.72) | 190× (88.9) | 55× (25.6) | 66× (31.1) | wrong | 10× (4.82) | wrong | failed | failed | 143× (67.1), off by 6e-04 | 1,020× (478), off by 6e-04 | 1,370× (642), off by 6e-04 | 1,024× (480), off by 6e-04 | 3,353× (1,571), off by 6e-04 | - | - | 72× (34.0) |
| C9/L1/seq | 0.44 | 32× (14.1) | 1.6× (0.70) | 12× (5.44) | 22× (9.46) | 67× (29.3) | 8.9× (3.90) | 11× (4.59) | 6.8× (2.98) | 24× (10.5) | 27× (11.6) | 179× (78.1) | 30× (13.0) | 45× (19.4) | failed | failed | over 20 s | 41× (17.8) | 41× (17.7) | failed | 152× (66.4) | - | - | 4.8× (2.09) |
| C9/L1/multi | 0.42 | 28× (11.7) | 1.7× (0.71) | 13× (5.40) | 21× (8.84) | 37× (15.5) | 6.6× (2.75) | 44× (18.4) | - | 26× (10.7) | 27× (11.1) | 183× (76.6) | 27× (11.3) | - | - | - | - | 43× (18.1) | 29× (12.1) | 39× (16.3) | - | - | - | - |
| C9/L2/seq | 8.65 | 52× (449) | 2.4× (20.9) | 39× (335) | 117× (1,008) | 518× (4,477) | 36× (311) | 27× (232) | 31× (271) | 48× (413) | 58× (504) | failed | 76× (655) | 80× (694) | failed | failed | over 20 s | 81× (699) | 218× (1,888) | failed | 528× (4,572) | - | - | 17× (148) |
| C9/L2/multi | 7.04 | 30× (209) | 1.9× (13.5) | 23× (160) | 82× (579) | 51× (358) | 31× (216) | 89× (630) | - | wrong | 24× (168) | failed | 44× (311) | - | - | - | - | 62× (434) | 68× (479) | 106× (748) | - | - | - | - |
| C9/L3/seq | 251 | over 60 s | 2.5× (637) | over 25 s |  |  |  |  |  |  |  |  | over 30 s |  |  |  | over 20 s |  |  | failed |  |  |  |  |
| C9/L3/multi | 165 | 107× (17,622) | 3.0× (498) | 109× (17,975) |  |  |  |  |  |  |  |  | over 30 s |  |  |  | - |  |  | - |  |  |  |  |
| C10/tangent-hole | 0.051 | 53× (2.71) | 32× (1.65), off by 1e-04 | 20× (1.02) | 37× (1.88) | 331× (16.9) | failed | 20× (1.04) | - | 60× (3.09) | failed | failed | 57× (2.92) | wrong | failed | failed | failed | 398× (20.4), off by 7e-05 | 6,377× (326), off by 1e-04 | 4,390× (225), off by 1e-04 | 3,228× (165), off by 1e-04 | - | - | 67× (3.41) |
| C10/tangent-boss | 0.043 | 37× (1.59) | 24× (1.05), off by 7e-05 | 10× (0.44) | 32× (1.37) | 269× (11.6) | 292× (12.6) | 15× (0.64) | 54× (2.33) | 29× (1.24) | 36× (1.57) | failed | 53× (2.29) | wrong | failed | failed | 174× (7.51), off by 7e-05 | 3,339× (144), off by 7e-05 | 7,066× (305), off by 7e-05 | wrong | 4,171× (180), off by 7e-05 | - | - | 75× (3.23) |
| C10/cyl+cyl-tangent | 0.051 | 79× (4.08) | 21× (1.07), off by 4e-04 | 18× (0.95) | 16× (0.84) | 409× (21.0) | 586× (30.1) | 26× (1.31) | 71× (3.65) | 77× (3.93) | 21× (1.08) | failed | 88× (4.51) | 598× (30.7) | failed | failed | 19× (0.95), off by 4e-04 | 722× (37.1), off by 4e-04 | 9,886× (508), off by 4e-04 | 9,995× (513), off by 4e-04 | 1,713× (88.0), off by 4e-04 | - | - | 102× (5.22) |
| C10/cyl-cyl-inner-tangent | 0.050 | 51× (2.53) | 47× (2.34), off by 4e-04 | 16× (0.79) | 610× (30.5) | 388× (19.4) | failed | 32× (1.62) | - | 49× (2.44) | failed | failed | wrong | wrong | failed | failed | failed | 802× (40.1), off by 9e-03 | 9,327× (467), off by 4e-04 | 18,924× (947), off by 4e-04 | 14,926× (747), off by 4e-04 | - | - | failed |
| C10/coincident-wall | 0.039 | 64× (2.47) | 224× (8.68), off by 1e-04 | 46× (1.79) | 137× (5.28) | 831× (32.2) | 539× (20.8) | 35× (1.36) | 239× (9.24) | 153× (5.93) | 50× (1.93) | 225× (8.71) | 387× (15.0) | 1,250× (48.4) | failed | failed | 1,698× (65.7), off by 1e-04 | 7,566× (293), off by 1e-04 | 9,650× (373), off by 1e-04 | 60,094× (2,324), off by 1e-04 | 35,513× (1,374), off by 1e-04 | - | - | 271× (10.5) |
| C10/same-hole-again | 0.029 | 52× (1.50) | 131× (3.78), off by 1e-04 | 54× (1.58) | 46× (1.33) | 828× (24.0) | 606× (17.5) | 48× (1.40) | 280× (8.12) | 111× (3.22) | 150× (4.34) | 212× (6.13) | 533× (15.4) | 1,124× (32.5) | failed | failed | 2,674× (77.4), off by 1e-04 | 10,879× (315), off by 1e-04 | 13,335× (386), off by 1e-04 | over 20 s | 30,572× (885), off by 1e-04 | - | - | failed |
| C11/fillet-box12 | no function | 5.79 | - | 3.44 | 7.78 | 85.4 | 1.48 | 0.36 | wrong | 23.4 | 27.5 | - | 2.05 | 2.79 | - | - | - | - | - | - | - | - | - | - |
| C11/bracket-fillet1 | no function | 6.18 | - | 0.82 | 4.04 | 55.1 | 1.74 | 5.53 | 3.28 | 4.22 | 1.60 | - | 1.10 | - | - | - | - | - | - | - | - | - | - | - |
| C11/bracket-fillet2 | no function | 11.6 | - | 2.32 | 12.2 | 54.9 | 12.3 | failed | failed | 17.0 | wrong | - | 3.07 | - | - | - | - | - | - | - | - | - | - | - |
| C11/chamfer-box12 | no function | 5.47 | - | 37.1 | wrong | 37.3 | 1.08 | - | 59.4 | 15.0 | 1.21 | - | failed | 0.079 | - | - | - | - | - | - | - | - | - | - |
| C12 | no function | 3.85 | - | 0.31 | 7.45 | 10.3 | 0.76 | 16.0 | 0.29 | 7.49 | 0.20 | - | 0.070 | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab-box | 0.58 | 87× (50.9) | - | - | - | - | - | - | - | - | - | - | 69× (40.5) | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab-slab | 2.36 | 55× (129) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab+slab | 2.38 | 56× (133) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab*slab | 2.36 | 56× (132) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C14/gap/1e-9 | 0.060 | 22× (1.34) | 2.5× (0.15), off by 5e-11 | 16× (0.95) | 13× (0.75) | 63× (3.83) | 7.3× (0.44) | 12× (0.70) | 3.5× (0.21) | 8.0× (0.48) | 10× (0.61) | 14× (0.83) | 13× (0.77) | 14× (0.85) | 15× (0.92) | 5.4× (0.33) | **1.3×** (0.081) | 25× (1.49) | 7.4× (0.44) | **1.3×** (0.076) | 35× (2.10) | - | - | 2.9× (0.18) |
| C14/overlap/1e-9 | 0.061 | 25× (1.54) | 2.3× (0.14), off by 2e-11 | 16× (0.97) | 12× (0.75) | 63× (3.81) | 7.7× (0.47) | 14× (0.86) | 3.2× (0.20) | 7.5× (0.45) | 9.6× (0.58) | 9.6× (0.58) | 12× (0.73) | 14× (0.85) | failed | 6.5× (0.39) | 75× (4.57) | 45× (2.75) | 66× (4.03) | 23× (1.40) | 413× (25.1) | - | - | 3.1× (0.19) |
| C14/step/1e-9 | 0.11 | 30× (3.24) | 1.6× (0.17), off by 2e-11 | 19× (2.00) | 14× (1.55) | 68× (7.26) | 8.6× (0.92) | 14× (1.46) | 4.4× (0.47) | 12× (1.28) | 14× (1.49) | 182× (19.5) | 13× (1.39) | 9.2× (0.99) | failed | over 20 s | 42× (4.49) | 71× (7.65) | 42× (4.54) | 22× (2.36) | 374× (40.1) | - | - | 3.3× (0.35) |
| C14/gap/1e-7 | 0.061 | 23× (1.40) | 2.2× (0.13), off by 5e-09 | 22× (1.37) | 14× (0.83) | 63× (3.84) | failed | 17× (1.02) | 3.3× (0.20) | 8.9× (0.54) | 10× (0.62) | 6.3× (0.39) | 12× (0.74) | 20× (1.26) | 16× (1.00) | 5.4× (0.33) | **1.3×** (0.079) | 23× (1.43) | 8.5× (0.53) | **1.2×** (0.073) | 42× (2.57) | - | - | 2.9× (0.18) |
| C14/overlap/1e-7 | 0.060 | 26× (1.58) | 2.2× (0.13), off by 2e-09 | 26× (1.54) | 14× (0.81) | 64× (3.81) | 8.4× (0.50) | 12× (0.74) | 3.7× (0.22) | 8.8× (0.53) | 9.8× (0.59) | 11× (0.66) | 12× (0.73) | 14× (0.85) | failed | 6.6× (0.40) | 70× (4.18) | 32× (1.90) | 50× (2.98) | 24× (1.42) | 450× (27.0) | - | - | 3.2× (0.19) |
| C14/step/1e-7 | 0.20 | 17× (3.49) | **0.9×** (0.17), off by 2e-09 | 14× (2.70) | 9.5× (1.89) | 36× (7.21) | failed | 7.5× (1.50) | 2.2× (0.45) | 6.8× (1.36) | failed | 66× (13.3) | 6.9× (1.37) | 6.4× (1.28) | failed | over 20 s | 25× (4.90) | 52× (10.4) | 19× (3.72) | 17× (3.36) | 221× (44.0) | - | - | 1.8× (0.37) |
| C14/gap/1e-5 | 0.047 | 13× (0.61) | 2.0× (0.094) | 14× (0.68) | 14× (0.65) | 81× (3.82) | 17× (0.80) | 20× (0.93) | failed | 6.8× (0.32) | 13× (0.62) | 6.4× (0.30) | 13× (0.62) | 10× (0.49) | 19× (0.92) | 7.0× (0.33) | 1.7× (0.080) | 31× (1.48) | 9.3× (0.44) | 1.5× (0.073) | 47× (2.25) | - | - | 3.1× (0.15) |
| C14/overlap/1e-5 | 0.074 | 54× (4.01) | 2.0× (0.15) | 13× (0.99) | 13× (0.93) | 51× (3.79) | 7.5× (0.56) | 16× (1.22) | 2.7× (0.20) | 4.7× (0.35) | 11× (0.85) | 7.2× (0.53) | 11× (0.82) | 13× (0.94) | 24× (1.78) | 6.1× (0.45) | 42× (3.09) | 46× (3.41) | 37× (2.70) | 16× (1.16) | 377× (27.8) | - | - | 3.2× (0.24) |
| C14/step/1e-5 | 0.11 | 31× (3.38) | 2.0× (0.22) | 13× (1.41) | 16× (1.71) | 109× (12.0) | 7.8× (0.86) | 13× (1.48) | failed | 10× (1.15) | 22× (2.44) | 70× (7.72) | 21× (2.26) | 9.3× (1.03) | failed | over 20 s | 42× (4.57) | 94× (10.3) | 49× (5.39) | 28× (3.05) | 271× (29.8) | - | - | failed |
| C14/gap/1e-3 | 0.048 | 17× (0.79) | 1.8× (0.088) | 14× (0.65) | 15× (0.71) | 77× (3.68) | 17× (0.83) | 20× (0.94) | 3.4× (0.16) | 6.6× (0.32) | 13× (0.65) | 5.5× (0.26) | 13× (0.60) | 10× (0.49) | 14× (0.68) | 6.9× (0.33) | 1.6× (0.077) | 30× (1.42) | 11× (0.51) | 1.5× (0.073) | 44× (2.08) | - | - | 3.0× (0.14) |
| C14/overlap/1e-3 | 0.075 | 45× (3.36) | 1.8× (0.13) | 13× (0.97) | 12× (0.90) | 84× (6.30) | 7.5× (0.56) | 15× (1.11) | 4.7× (0.36) | 5.7× (0.43) | 9.7× (0.73) | 10× (0.76) | 12× (0.91) | 14× (1.02) | 30× (2.29) | 6.0× (0.45) | 52× (3.89) | 45× (3.38) | 51× (3.81) | 18× (1.34) | 236× (17.8) | - | - | 3.2× (0.24) |
| C14/step/1e-3 | 0.11 | 29× (3.27) | 1.9× (0.21) | 10× (1.15) | 13× (1.46) | 91× (10.1) | 8.0× (0.89) | 13× (1.45) | 4.3× (0.48) | 10.0× (1.10) | 14× (1.50) | 110× (12.2) | 14× (1.54) | 9.8× (1.09) | failed | failed | 48× (5.29) | 95× (10.5) | 48× (5.34) | 37× (4.12) | 292× (32.3) | - | - | 3.4× (0.37) |
| C15/plate32 | 6.70 | 3,064× (20,538) | - | over 25 s |  |  |  |  |  |  |  |  | 89× (598) |  |  |  |  |  |  |  |  |  |  |  |
| C15/ball | 0.76 | 58× (43.9) | - | 36× (27.3) | 8.0× (6.02) | 1,936× (1,466) | 29× (21.6) | 39× (29.6) | 17× (12.6) | wrong | 28× (21.3) | failed | 55× (42.0) | - | failed | failed | - | - | - | - | - | - | - | - |
| C15/ring | 0.67 | 86× (58.3) | - | 34× (23.0) | 16× (10.5) | 776× (523) | 30× (20.1) | 47× (31.7) | 54× (36.4) | wrong | 15× (10.0) | - | 37× (25.0) | - | failed | failed | - | over 10 s | - | - | - | - | - | - |
| C15/slab | 6.06 | 21× (124) | - | - | - | - | - | - | - | - | - | - | 30× (184) | - | - | - | - | - | - | - | - | - | - | - |
| C15/rounded-block | no function | 15.9 | - | 12.1 | 2.06 | 1,884 | 6.03 | 11.5 | 41.9 | wrong | 1.96 | - | 10.3 | - | - | - | - | - | - | - | - | - | - | - |
| C15/bracket | no function | 14.0 | - | 9.04 | 1.97 | 419 | 4.79 | failed | failed | wrong | 5.63 | - | 6.77 | - | - | - | - | - | - | - | - | - | - | - |
| C16/mass/plate32 | 0.19 | 465× (86.2) | over 30 s | over 25 s |  |  |  |  |  |  |  |  | 928× (172) |  |  |  |  |  |  |  |  |  |  |  |
| C16/mass/bracket | no function | 0.73 | - | 0.28 | 23.7 | 30.4 | 11.2 | failed | failed | 146 | wrong | - | 1.31 | - | - | - | - | - | - | - | - | - | - | - |
| C16/points/plate10 | 7.33 | 4,381× (32,103) | 13× (96.4) | over 25 s |  |  |  |  |  |  |  |  | 439× (3,217) |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/plate10 | 31.3 | 686× (21,494) | 46× (1,447) | over 25 s |  |  |  |  |  |  |  |  | 52× (1,627) |  |  |  |  |  |  |  |  |  |  |  |
| C16/points/ring | 13.7 | 198× (2,721) | 3.5× (48.1) | 52× (709) |  |  |  |  |  |  |  |  | 207× (2,844) |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/ring | 320 | 2.2× (709) | 2.3× (725) | 2.8× (882) |  |  |  |  |  |  |  |  | 4.7× (1,511) |  |  |  |  |  |  |  |  |  |  |  |
| C16/points/bracket | no function | 7,453 | - | 353 |  |  |  |  |  |  |  |  | 3,095 |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/bracket | no function | 1,696 | - | 647 |  |  |  |  |  |  |  |  | 2,138 |  |  |  |  |  |  |  |  |  |  |  |
| C17/export | 5.42 | 300× (1,624) | - | over 25 s |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C17/import | 19.7 | 179× (3,524) | - | over 25 s |  |  |  |  |  |  |  |  | 4.5× (89.3) |  |  |  |  |  |  |  |  |  |  |  |
| C19/boxes | 0.013 | 87× (1.16) | 2.4× (0.032), off by 4e-12 | 2.5× (0.033) | - | - | 45× (0.60) | - | - | - | - | - | 1.5× (0.021) | - | - | - | - | - | - | - | - | - | - | - |
| C19/boxes/again | 0.009 | 125× (1.15) | 3.4× (0.031), off by 4e-12 | 4.4× (0.040) | - | - | 49× (0.45) | - | - | - | - | - | 2.2× (0.020) | - | - | - | - | - | - | - | - | - | - | - |
| C19/rods | 0.010 | 358× (3.59) | 2,673× (26.8), off by 7e-07 | 565× (5.66) | - | - | 2,088× (20.9) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/rods/again | 0.009 | 389× (3.58) | 2,909× (26.8), off by 7e-07 | 220× (2.02) | - | - | 2,391× (22.0) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/rings | 0.016 | 375× (6.11) | over 30 s | 4,504× (73.3) | - | - | 1,987× (32.3) | - | - | - | - | - | wrong | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C19/rings/again | 0.015 | 417× (6.31) | over 30 s | 428× (6.47) | - | - | 1,902× (28.8) | - | - | - | - | - | wrong | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C19/cone-ring | 0.029 | 260× (7.46) | 70,025× (2,006), off by 9e-04 | 3,700× (106) | - | - | 1,654× (47.4) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/cone-ring/again | 0.024 | 317× (7.60) | 51,915× (1,243), off by 9e-04 | 3,203× (76.7) | - | - | 1,984× (47.5) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ball | 0.53 | 5.0× (2.62) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ball/again | 0.12 | 21× (2.62) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ring | 0.59 | 6.2× (3.65) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ring/again | 0.16 | 23× (3.62) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-slab | 5.46 | 6.8× (37.1) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-slab/again | 3.66 | 11× (39.9) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/plate10-pin | 0.045 | 207× (9.42) | 74,758× (3,396), off by 3e-04 | 2,148× (97.6) | - | - | over 20 s | - | - | - | - | over 20 s | wrong | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C19/plate10-pin/again | 0.027 | 271× (7.43) | 81,141× (2,225), off by 3e-04 | 429× (11.8) | - | - | over 20 s | - | - | - | - | over 20 s | wrong | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C19/plate10-plate10 | 2.23 | 413× (922) | over 30 s | 554× (1,238) |  |  |  |  |  |  |  | over 20 s | 10× (22.6) |  |  |  |  |  |  |  |  |  |  |  |
| C19/plate10-plate10/again | 2.14 | 528× (1,130) | over 30 s | over 20 s | - | - | over 20 s | - | - | - | - | over 20 s | 10× (22.3) | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C19/random | 4.80 | wrong | over 30 s | 1,579× (7,577) |  |  |  |  |  |  |  | - | wrong |  |  |  |  |  |  |  |  |  |  |  |
| C20/assembly1000 | 5.28 | 143× (756) | - | over 25 s |  |  |  |  |  |  |  |  | - |  |  |  |  |  |  |  |  |  |  |  |
| C21/block-hole | 0.064 | 31× (1.97) | - | 14× (0.88) | 33× (2.09) | - | 1,071× (68.0) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C21/torus | 0.094 | 334× (31.3) | - | 342× (32.0) | 62× (5.83) | - | 3,011× (282) | - | - | - | - | - | wrong | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C21/plate32 | 9.55 | 34× (327) | - | over 25 s |  |  |  |  |  |  |  |  | wrong |  |  |  |  |  |  |  |  |  |  |  |
| C21/plate32-across | 2.76 | 53× (146) | - | over 25 s |  |  |  |  |  |  |  |  | wrong |  |  |  |  |  |  |  |  |  |  |  |
| C21/menger2 | 0.48 | 61× (29.0) | - | 134× (63.9) | 194× (92.7) | - | 183× (87.5) | - | - | - | - | failed | **0.2×** (0.10) | - | - | - | - | - | - | - | - | - | - | - |
| C21/slab | 0.80 | 102× (81.6) | - | - | - | - | - | - | - | - | - | - | 6.8× (5.40) | - | - | - | - | - | - | - | - | - | - | - |
| C22/block-hole | 0.14 | 23× (3.34) | 27× (3.90), off by 2e-05 | 12× (1.69) | 28× (4.04) | 305× (43.3) | 695× (98.8) | - | - | - | - | - | 26× (3.69) | - | - | - | - | - | - | - | - | - | - | - |
| C22/torus | 0.40 | 80× (31.8) | 268× (107), off by 8e-04 | 130× (51.9) | 23× (9.19) | 711× (283) | 946× (376) | - | - | - | - | - | 28× (11.2) | - | - | - | - | - | - | - | - | - | - | - |
| C22/plate32 | 23.5 | 36× (840) | over 30 s | over 25 s |  |  |  |  |  |  |  |  | 20× (480) |  |  |  |  |  |  |  |  |  |  |  |
| C22/plate32-across | 7.96 | 89× (706) | over 30 s | over 25 s |  |  |  |  |  |  |  |  | 59× (468) |  |  |  |  |  |  |  |  |  |  |  |
| C22/menger2 | 2.35 | 27× (64.6) | 2.5× (5.85) | 47× (110) | 75× (176) | 456× (1,072) | 42× (98.7) | - | - | - | - | failed | 23× (53.9) | - | - | - | - | - | - | - | - | - | - | - |
| C22/slab | 1.37 | 33× (44.7) | - | - | - | - | - | - | - | - | - | - | 50× (69.2) | - | - | - | - | - | - | - | - | - | - | - |
| C23/H50/build | 2.82 | 123× (347) | 414× (1,164), off by 7e-06 | 55× (156) | 83× (235) | over 20 s | over 20 s | 78× (220) | over 20 s | 57× (161) | 74× (208) | failed | 83× (233) | over 20 s | failed | failed | over 30 s | over 30 s | over 20 s | over 20 s | over 20 s | - | - | 1,272× (3,583) |
| C23/H50/change | 2.56 | 151× (385) | 458× (1,171), off by 8e-06 | 54× (138) | 96× (245) | over 20 s | over 20 s | 85× (217) | over 20 s | 110× (282) | 83× (212) | failed | 88× (224) | over 20 s | failed | failed | over 30 s | over 30 s | over 20 s | over 20 s | over 20 s | - | - | 1,570× (4,016) |
| C23/H100/build | 6.52 | 226× (1,471) | 597× (3,891), off by 1e-05 | 111× (721) | 148× (962) | over 20 s | over 20 s | 122× (795) | over 20 s | 140× (912) | 155× (1,012) | failed | 145× (945) | over 20 s | failed | failed | over 30 s | over 10 s | over 20 s | over 20 s | over 20 s | - | - | over 20 s |
| C23/H100/change | 6.70 | 239× (1,602) | 582× (3,897), off by 1e-05 | 106× (713) | 152× (1,018) | over 20 s | over 20 s | 116× (775) | over 20 s | over 20 s | 113× (759) | failed | 139× (934) | over 20 s | failed | failed | over 30 s | over 10 s | over 20 s | over 20 s | over 20 s | - | - | over 20 s |
| C23/H200/build | 17.5 | 331× (5,782) | over 30 s | over 25 s |  | over 20 s |  |  |  |  |  | failed | 191× (3,339) |  |  |  |  |  |  |  |  |  |  |  |
| C23/H200/change | 16.2 | 357× (5,803) | 629× (10,222), off by 3e-05 | over 25 s |  | over 20 s |  |  |  |  |  | failed | 207× (3,369) |  |  |  |  |  |  |  |  |  |  |  |
| C24/place | 0.058 | over 60 s | 90× (5.19), off by 2e-04 | 2,057× (119) |  |  |  |  |  |  |  |  | 983× (56.8) |  |  |  |  |  |  |  |  |  |  |  |
| C24/mass | 0.031 | 113× (3.51) | 30,959× (966), off by 2e-04 | 107,583× (3,357) |  |  |  |  |  |  |  |  | 48,525× (1,514) |  |  |  |  |  |  |  |  |  |  |  |
| C25/field-box | 0.61 | 114× (69.5) | - | 156× (94.9) | 2.7× (1.65) | - | - | - | - | - | - | - | 39× (23.8) | - | - | - | - | - | - | - | - | - | - | - |
| C25/field-field | 4.19 | 33× (139) | - | 60× (249) | **1.3×** (5.36) | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C25/field+field | 4.36 | 33× (142) | - | 40× (174) | **1.4×** (5.91) | - | - | - | - | - | - | - | 19× (85.0) | - | - | - | - | - | - | - | - | - | - | - |
| C26/grid3 | 3.08 | 9.0× (27.7) | 3.3× (10.1) | 7.5× (23.1) | 42× (128) | 39× (119) | 235× (724) | 37× (115) | - | 17× (53.2) | - | - | 26× (78.7) | - | - | - | - | 36× (111) | 6.8× (20.9) | 1.5× (4.77), off by 1e-02 | - | - | - | - |
| C26/grid7x4x4 | 12.4 |  | 2.7× (34.1) | 19× (240) | 72× (895) | 44× (544) | over 20 s | 50× (623) | - | 19× (238) | - | - | 133× (1,657) | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C26/grid6 | 24.8 | 18× (446) | 2.9× (71.2) | 20× (491) | 66× (1,635) | 48× (1,187) | over 20 s | 55× (1,359) | - | 18× (439) | - |  | 244× (6,063) | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C26/grid10 | 141 | 15× (2,088) | 2.5× (347) |  |  |  |  |  |  |  |  |  | over 20 s |  |  |  | - |  |  | - |  |  |  |  |
| C26/wall6 | 3.92 | 14× (53.1) | 2.2× (8.79) | 12× (45.1) | 24× (95.8) | 45× (175) | 54× (211) | 30× (117) | - | 20× (77.4) | - |  | 19× (76.3) | - | - | - | - | 26× (101) | - | - | - | - | - | - |
| C26/wall20 | 47.0 | 16× (735) | 2.4× (112) |  |  |  |  |  |  |  |  |  | 201× (9,418) |  |  |  | - |  |  | - |  |  |  |  |
| C27/read/bracket-5 | 0.25 | 54× (13.5) | - | 54× (13.5) | 95× (23.6) | 2,060× (514) | 50× (12.5) | 21× (5.17) | - | - | failed |  | 3.7× (0.93) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/bracket-5 | 0.056 | 71× (4.01) | - | 313× (17.6) | 19× (1.04) | 9,271× (522) | 757× (42.6) | 32× (1.82) | - | - | failed |  | 28× (1.60) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/bracket-6 | 0.25 | 44× (11.1) | - | 46× (11.4) | 83× (20.6) | over 20 s | 50× (12.4) | 13× (3.16) | - | - | failed |  | 3.6× (0.90) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/bracket-6 | 0.057 | 65× (3.68) | - | 213× (12.1) | 17× (0.96) | over 20 s | 708× (40.3) | 31× (1.78) | - | - | failed |  | 25× (1.41) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/wavy-5 | 2.28 | 9.2× (21.0) | - | 23× (51.8) | 19× (43.3) | 31× (70.0) | over 20 s | 6.9× (15.8) | - | - | failed |  | **1.0×** (2.22) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/wavy-5 | 0.46 | 68× (31.1) | - | 166× (75.9) | 73× (33.5) | 192× (87.7) | over 20 s | 26× (11.9) | - | - | failed |  | 283× (129) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/wavy-6 | 2.37 | 11× (26.2) | - | 28× (67.2) | 59× (140) | 29× (69.1) | over 20 s | 4.3× (10.3) | - | - | failed |  | **1.0×** (2.33) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/wavy-6 | 0.43 | 54× (23.6) | - | 133× (57.7) | 71× (31.0) | 197× (85.4) | over 20 s | 20× (8.86) | - | - | failed |  | 297× (129) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C28/crossing | 0.60 | 54× (32.6) | - | - | - | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | 151× (91.2) | 975× (588) | - |
| C28/roof | 0.70 | 22× (15.3) | - | - | - | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | 105× (73.9) | 1,079× (760) | - |

## Time on the wall with as many threads as the kernel likes, least of the runs

The first column is Heartwood in ms. The others are factors, with ms in brackets.

| Case | Heartwood | OpenCASCADE 8.0.1 | Manifold 4.0.0 | springrep 2.6.1 | next.BREP 0.40.0 | SolidCraft 0.69.1 (solidcore) | arris 0.15.0 | cad-kernel 0.42.1 | anvil-brep 0.2.0 | SMLib (smlib-rs) | remus 2026.2.2 | keel 0.1 (f8b68bb) | brepkit 4.12.12 | vcad-kernel 0.10.0 | truck (32d7780) | monstertruck 0.4.3 | CGAL 6.2.1 corefinement | CGAL 6.2.1 Nef polyhedra | geogram 1.10.2 | Cherchi et al. (7bd6c26) | libigl 2.6.3 | SISL 4.7 (3eab298) | GoTools 5.0 (084589a) | SolveSpace (1afc496) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| C1 | 0.038 | 43× (1.65) | 41× (1.55), off by 2e-05 | 11× (0.42) | 5.5× (0.21) | 171× (6.53) | 1,340× (51.2) | 27× (1.02) | 317× (12.1) | 310× (11.9) | **1.0×** (0.037) | 148× (5.65) | 19× (0.72) | 1,674× (64.0) | failed | 10,063× (384) | 2,646× (101), off by 2e-05 | 935× (35.7), off by 2e-05 | 9,148× (349), off by 2e-05 | 18,197× (695), off by 2e-05 | 4,826× (184), off by 2e-05 | - | - | 263× (10.0) |
| C2 | 0.078 | 36× (2.80) | 1.6× (0.13) | 11× (0.85) | 12× (0.93) | 48× (3.75) | 7.3× (0.57) | 14× (1.06) | 5.3× (0.41) | 12× (0.94) | 14× (1.12) | 15× (1.14) | 17× (1.28) | 9.9× (0.77) | 5.4× (0.42) | 5.8× (0.45) | 2.3× (0.18) | 6.6× (0.51) | 19× (1.48) | 6.6× (0.51) | 30× (2.32) | - | - | 2.5× (0.20) |
| C3 | 0.077 | 17× (1.28) | **1.5×** (0.11) | 8.6× (0.66) | 11× (0.82) | 55× (4.24) | 6.8× (0.53) | 14× (1.04) | 2.7× (0.20) | 17× (1.29) | 9.3× (0.71) | 116× (8.96) | 13× (0.99) | 8.8× (0.67) | failed | failed | 3.1× (0.24) | 55× (4.26) | 21× (1.63) | wrong | 45× (3.46) | - | - | 2.5× (0.20) |
| C4/N4/seq | 0.33 | 181× (59.2) | 72× (23.5), off by 2e-04 | 309× (101) | 19× (6.25) | 2,867× (939) | over 20 s | 367× (120) | 1,345× (440) | 735× (241) | 5.0× (1.65) | 3,469× (1,136) | 326× (107) | 6,810× (2,230) | over 20 s | over 20 s | 18,475× (6,050), off by 2e-04 | over 30 s | over 20 s | over 20 s | over 20 s | - | - | 1,351× (442) |
| C4/N4/multi | 0.25 | 47× (11.9) | 97× (24.6), off by 2e-04 | 62× (15.7) | 25× (6.38) | 352× (89.2) | 2,018× (511) | 4,670× (1,183) | - | 1,985× (503) | 93× (23.6) | 4,041× (1,023) | 65× (16.5) | - | - | - | - | 88,412× (22,386), off by 2e-04 | 34,050× (8,622), off by 2e-04 | over 20 s | - | - | - | - |
| C4/N10/seq | 3.07 | 404× (1,240) | 45× (139), off by 2e-04 | 754× (2,312) | 131× (402) | over 20 s | over 20 s | 745× (2,284) | over 20 s | 1,171× (3,589) | 27× (84.1) | over 20 s | 753× (2,309) | over 20 s | failed | failed | over 30 s | over 30 s | over 20 s | over 20 s | over 20 s | - | - | over 20 s |
| C4/N10/multi | 1.14 | 66× (75.5) | 125× (143), off by 2e-04 | 155× (176) | 124× (141) | 1,727× (1,968) | over 20 s | 6,398× (7,292) | - | 3,973× (4,528) | 884× (1,007) | over 20 s | 57× (64.9) | - | - | - | - | over 30 s | - | - | - | - | - | - |
| C4/N32/seq | 137 | over 60 s | 12× (1,679), off by 2e-04 | over 25 s |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C4/N32/multi | 15.0 | 109× (1,638) | 150× (2,254), off by 2e-04 | over 25 s |  |  |  |  |  |  |  |  | 109× (1,641) |  |  |  |  |  |  |  |  |  |  |  |
| C5 | 0.27 | 810× (221) | 853× (233), off by 2e-04 | over 25 s |  |  |  |  |  |  |  |  | 2,703× (738) |  |  |  |  |  |  |  |  |  |  |  |
| C6/common | 0.086 | 68× (5.79) | 50× (4.31), off by 6e-04 | 93× (7.92) | 108× (9.27) | 192× (16.5) | 5,319× (455) | 11× (0.97) | 228× (19.5) | 784× (67.1) | 89× (7.61) | failed | 138× (11.8) | 2.2× (0.19) | failed | failed | 6,568× (562), off by 6e-04 | 4,262× (365), off by 6e-04 | 9,656× (827), off by 6e-04 | 27,613× (2,364), off by 6e-04 | 9,220× (789), off by 6e-04 | - | - | 177× (15.2) |
| C6/fuse | 0.089 | 68× (6.04) | 61× (5.41), off by 4e-04 | 91× (8.08) | 111× (9.88) | 180× (16.0) | 4,979× (443) | 11× (1.02) | 236× (20.9) | 915× (81.4) | 87× (7.73) | failed | 132× (11.7) | wrong | failed | failed | 6,005× (534), off by 4e-04 | 4,900× (436), off by 4e-04 | 11,491× (1,022), off by 4e-04 | 59,816× (5,318), off by 4e-04 | 8,727× (776), off by 4e-04 | - | - | 170× (15.1) |
| C7 | 0.18 | 139× (24.6) | 21× (3.67), off by 4e-04 | 635× (112) | 13× (2.22) | 174× (30.9) | 2,001× (354) | 13× (2.38) | 2,003× (355) | 548× (97.0) | 49× (8.59) | failed | 135× (24.0) | 485× (85.8) | failed | 3,475× (615) | 707× (125), off by 4e-04 | 1,117× (198), off by 4e-04 | 4,779× (846), off by 4e-04 | 19,501× (3,454), off by 4e-04 | 2,805× (497), off by 4e-04 | - | - | 70× (12.4) |
| C8/sphere-box | 0.060 | 38× (2.29) | 131× (7.82), off by 1e-03 | 7.8× (0.47) | 27× (1.62) | 547× (32.6) | 160× (9.49) | 8.8× (0.52) | 31× (1.82) | 136× (8.07) | 74× (4.41) | failed | 44× (2.60) | wrong | failed | failed | 2,527× (150), off by 1e-03 | 44,761× (2,663), off by 1e-03 | 11,600× (690), off by 1e-03 | 5,161× (307), off by 1e-03 | 14,330× (853), off by 1e-03 | - | - | 392× (23.3) |
| C8/sphere+sphere | 0.053 | 135× (7.08) | 252× (13.2), off by 1e-03 | 6.3× (0.33) | 5.3× (0.28) | 1,325× (69.7) | 3,332× (175) | 8.6× (0.45) | 122× (6.41) | over 20 s | 201× (10.6) | failed | 107× (5.65) | 64× (3.34) | failed | failed | 6,082× (320), off by 9e-04 | over 30 s | 26,616× (1,400), off by 9e-04 | wrong | 36,208× (1,905), off by 9e-04 | - | - | 786× (41.3) |
| C8/cone-cylinder | 0.16 | 202× (32.8) | 18× (2.89), off by 4e-04 | 752× (122) | 12× (2.00) | 177× (28.8) | 1,880× (306) | 32× (5.20) | 393× (64.0) | 604× (98.3) | 380× (61.8) | failed | 105× (17.0) | 149× (24.3) | failed | 10,807× (1,759) | 823× (134), off by 4e-04 | 1,396× (227), off by 4e-04 | 5,778× (941), off by 4e-04 | 30,541× (4,972), off by 4e-04 | 3,596× (585), off by 4e-04 | - | - | 104× (16.9) |
| C8/torus-box | 0.046 | 39× (1.81) | 386× (17.9), off by 8e-04 | 11× (0.52) | 34× (1.56) | 1,826× (84.5) | 278× (12.8) | 12× (0.55) | 262× (12.1) | over 20 s | 56× (2.58) | wrong | 89× (4.14) | wrong | failed | failed | 6,264× (290), off by 8e-04 | 124,710× (5,774), off by 8e-04 | 28,070× (1,300), off by 8e-04 | 24,952× (1,155), off by 8e-04 | 52,726× (2,441), off by 8e-04 | - | - | 512× (23.7) |
| C8/torus*cylinder | 0.47 | 53× (24.9) | 14× (6.72), off by 6e-04 | 317× (147) | 5.3× (2.48) | 131× (60.9) | 845× (393) | 14× (6.64) | 761× (354) | 184× (85.6) | 135× (62.7) | wrong | 19× (8.74) | wrong | failed | failed | 426× (198), off by 6e-04 | 3,011× (1,401), off by 6e-04 | 2,738× (1,274), off by 6e-04 | 3,254× (1,514), off by 6e-04 | 3,344× (1,556), off by 6e-04 | - | - | 72× (33.5) |
| C9/L1/seq | 0.43 | 32× (13.9) | 1.6× (0.70) | 54× (23.4) | 21× (9.21) | 69× (29.7) | 10× (4.45) | 17× (7.19) | 16× (6.95) | 61× (26.3) | 26× (11.4) | 575× (249) | 65× (28.2) | 44× (19.0) | failed | failed | over 20 s | 41× (17.6) | 41× (17.8) | failed | 152× (65.7) | - | - | 4.8× (2.09) |
| C9/L1/multi | 0.41 | 28× (11.3) | 1.7× (0.71) | 42× (17.3) | 21× (8.62) | 37× (15.3) | 6.6× (2.71) | 76× (31.4) | - | 128× (53.0) | 27× (11.0) | 561× (231) | 58× (23.8) | - | - | - | - | 43× (17.9) | 29× (12.0) | 22× (8.93) | - | - | - | - |
| C9/L2/seq | 8.48 | 52× (444) | **1.4×** (12.1) | 160× (1,357) | 258× (2,187) | 636× (5,396) | 92× (780) | 67× (569) | 171× (1,453) | 163× (1,380) | 187× (1,587) | failed | 184× (1,559) | 115× (971) | failed | failed | over 20 s | 258× (2,189) | 458× (3,881) | failed | 535× (4,536) | - | - | 17× (146) |
| C9/L2/multi | 5.17 | 40× (207) | 2.5× (12.9) | 121× (625) | 225× (1,161) | 95× (492) | 90× (465) | 398× (2,057) | - | wrong | 78× (405) | failed | 104× (539) | - | - | - | - | 249× (1,287) | 219× (1,130) | 51× (264) | - | - | - | - |
| C9/L3/seq | 212 | over 60 s | **0.8×** (173) | over 25 s |  |  |  |  |  |  |  |  | over 30 s |  |  |  | over 20 s |  |  | failed |  |  |  |  |
| C9/L3/multi | 77.1 | 199× (15,306) | 2.1× (161) | 304× (23,415) |  |  |  |  |  |  |  |  | over 30 s |  |  |  | - |  |  | - |  |  |  |  |
| C10/tangent-hole | 0.058 | 46× (2.70) | 28× (1.64), off by 1e-04 | 17× (1.01) | 32× (1.83) | 284× (16.5) | failed | 18× (1.07) | - | 121× (7.06) | failed | failed | 131× (7.58) | wrong | failed | failed | failed | 1,155× (67.1), off by 7e-05 | 13,144× (764), off by 1e-04 | 12,642× (734), off by 1e-04 | 2,811× (163), off by 1e-04 | - | - | 58× (3.38) |
| C10/tangent-boss | 0.051 | 31× (1.59) | 21× (1.05), off by 7e-05 | 8.8× (0.44) | 26× (1.34) | 225× (11.4) | 485× (24.5) | 13× (0.65) | 125× (6.30) | 25× (1.26) | 31× (1.55) | failed | 89× (4.50) | wrong | failed | failed | 386× (19.5), off by 7e-05 | 8,710× (440), off by 7e-05 | 18,545× (937), off by 7e-05 | wrong | 3,529× (178), off by 7e-05 | - | - | 63× (3.20) |
| C10/cyl+cyl-tangent | 0.060 | 58× (3.50) | 18× (1.08), off by 4e-04 | 16× (0.95) | 14× (0.82) | 357× (21.6) | 985× (59.6) | 22× (1.34) | 192× (11.6) | 196× (11.9) | 18× (1.06) | failed | 293× (17.7) | 495× (29.9) | failed | failed | 16× (0.96), off by 4e-04 | 1,797× (109), off by 4e-04 | 16,777× (1,015), off by 4e-04 | 30,976× (1,874), off by 4e-04 | 1,439× (87.1), off by 4e-04 | - | - | 86× (5.18) |
| C10/cyl-cyl-inner-tangent | 0.058 | 44× (2.54) | 37× (2.18), off by 4e-04 | 14× (0.79) | 1,079× (62.7) | 331× (19.2) | failed | 28× (1.63) | - | 110× (6.41) | failed | failed | wrong | wrong | failed | failed | failed | 2,039× (118), off by 9e-03 | 15,745× (915), off by 4e-04 | 46,667× (2,711), off by 4e-04 | 16,332× (949), off by 4e-04 | - | - | failed |
| C10/coincident-wall | 0.047 | 53× (2.46) | 82× (3.86), off by 1e-04 | 39× (1.82) | 110× (5.16) | 732× (34.3) | 865× (40.6) | 31× (1.44) | 625× (29.3) | 382× (17.9) | 41× (1.90) | 525× (24.6) | 917× (43.0) | 1,683× (78.9) | failed | failed | 2,863× (134), off by 1e-04 | 18,569× (871), off by 1e-04 | 20,885× (980), off by 1e-04 | 177,862× (8,342), off by 1e-04 | 36,457× (1,710), off by 1e-04 | - | - | 221× (10.4) |
| C10/same-hole-again | 0.036 | 41× (1.51) | 39× (1.41), off by 1e-04 | 43× (1.56) | 36× (1.30) | 936× (34.2) | 967× (35.3) | 92× (3.35) | 662× (24.2) | 227× (8.30) | 118× (4.33) | 494× (18.0) | 1,411× (51.5) | 1,738× (63.5) | failed | failed | 6,158× (225), off by 1e-04 | 27,102× (989), off by 1e-04 | 25,229× (921), off by 1e-04 | over 20 s | 24,066× (878), off by 1e-04 | - | - | failed |
| C11/fillet-box12 | no function | 5.72 | - | 15.4 | 7.56 | 137 | 1.45 | 0.36 | wrong | 71.4 | 59.4 | - | 4.05 | 2.72 | - | - | - | - | - | - | - | - | - | - |
| C11/bracket-fillet1 | no function | 6.10 | - | 0.81 | 3.93 | 60.4 | 3.73 | 9.44 | 7.24 | 12.0 | 1.58 | - | 1.08 | - | - | - | - | - | - | - | - | - | - | - |
| C11/bracket-fillet2 | no function | 11.5 | - | 8.30 | 11.9 | 57.1 | 25.5 | failed | failed | 50.3 | wrong | - | 5.04 | - | - | - | - | - | - | - | - | - | - | - |
| C11/chamfer-box12 | no function | 5.41 | - | 147 | wrong | 50.9 | 1.07 | - | 2,723 | 42.9 | 1.20 | - | failed | 0.084 | - | - | - | - | - | - | - | - | - | - |
| C12 | no function | 3.83 | - | 0.31 | 7.25 | 10.1 | 0.75 | 29.1 | 0.29 | 23.4 | 0.20 | - | 0.074 | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab-box | 0.58 | 39× (22.5) | - | - | - | - | - | - | - | - | - | - | 175× (101) | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab-slab | 2.31 | 36× (82.3) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab+slab | 2.34 | 33× (77.9) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab*slab | 2.32 | 39× (91.4) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C14/gap/1e-9 | 0.066 | 20× (1.34) | 2.3× (0.15), off by 5e-11 | 14× (0.95) | 11× (0.75) | 57× (3.74) | 6.7× (0.44) | 11× (0.71) | 3.2× (0.21) | 7.3× (0.48) | 9.2× (0.60) | 12× (0.82) | 12× (0.76) | 13× (0.84) | 18× (1.16) | 5.1× (0.33) | **1.4×** (0.092) | 23× (1.48) | 6.8× (0.45) | **1.3×** (0.086) | 32× (2.09) | - | - | 2.8× (0.19) |
| C14/overlap/1e-9 | 0.066 | 23× (1.54) | 2.3× (0.15), off by 2e-11 | 15× (0.96) | 11× (0.75) | 56× (3.72) | 7.1× (0.47) | 13× (0.86) | 3.0× (0.20) | 6.9× (0.46) | 8.7× (0.58) | 8.8× (0.58) | 11× (0.72) | 13× (0.83) | failed | 6.0× (0.40) | 69× (4.54) | 102× (6.75) | 60× (4.00) | 19× (1.28) | 386× (25.5) | - | - | 3.0× (0.20) |
| C14/step/1e-9 | 0.11 | 29× (3.22) | 1.6× (0.18), off by 2e-11 | 72× (8.00) | 13× (1.45) | 64× (7.08) | 8.3× (0.93) | 13× (1.47) | 4.2× (0.47) | 11× (1.27) | 13× (1.44) | 529× (59.0) | 12× (1.37) | 8.7× (0.97) | failed | over 20 s | 40× (4.46) | 174× (19.4) | 40× (4.50) | 13× (1.46) | 359× (40.0) | - | - | 3.2× (0.36) |
| C14/gap/1e-7 | 0.067 | 21× (1.40) | 2.2× (0.15), off by 5e-09 | 20× (1.35) | 12× (0.81) | 56× (3.76) | failed | 16× (1.05) | 3.1× (0.21) | 8.2× (0.55) | 8.9× (0.60) | 5.8× (0.39) | 11× (0.73) | 18× (1.23) | 1,100× (74.0) | 5.0× (0.34) | **1.3×** (0.090) | 21× (1.43) | 7.9× (0.53) | **1.3×** (0.084) | 38× (2.55) | - | - | 2.8× (0.19) |
| C14/overlap/1e-7 | 0.066 | 24× (1.58) | 2.2× (0.15), off by 2e-09 | 114× (7.56) | 12× (0.80) | 56× (3.72) | 7.6× (0.50) | 11× (0.75) | 3.3× (0.22) | 7.9× (0.53) | 8.7× (0.58) | 9.8× (0.65) | 11× (0.72) | 13× (0.83) | failed | 6.1× (0.40) | 62× (4.14) | 29× (1.89) | 45× (2.96) | 21× (1.41) | 408× (27.1) | - | - | 3.0× (0.20) |
| C14/step/1e-7 | 0.20 | 18× (3.46) | **0.9×** (0.18), off by 2e-09 | 44× (8.68) | 9.4× (1.86) | 36× (7.03) | failed | 8.2× (1.62) | 2.3× (0.45) | 6.9× (1.36) | failed | 188× (37.1) | 6.8× (1.35) | 6.3× (1.25) | failed | over 20 s | 25× (4.89) | 153× (30.1) | 19× (3.69) | 7.4× (1.47) | 225× (44.4) | - | - | 1.9× (0.38) |
| C14/gap/1e-5 | 0.052 | 12× (0.62) | 1.8× (0.091) | 13× (0.67) | 12× (0.65) | 72× (3.73) | 15× (0.79) | 19× (0.97) | failed | 6.2× (0.32) | 12× (0.61) | 5.9× (0.31) | 12× (0.61) | 9.2× (0.48) | 161× (8.40) | 6.5× (0.34) | 1.7× (0.090) | 28× (1.48) | 8.5× (0.44) | 1.6× (0.084) | 43× (2.25) | - | - | 3.0× (0.16) |
| C14/overlap/1e-5 | 0.080 | 43× (3.45) | 1.9× (0.16) | 12× (0.97) | 12× (0.92) | 46× (3.71) | 6.9× (0.55) | 15× (1.23) | 2.5× (0.20) | 4.4× (0.35) | 10× (0.83) | 6.6× (0.53) | 10× (0.81) | 11× (0.92) | 73× (5.89) | 5.7× (0.46) | 38× (3.07) | 92× (7.40) | 33× (2.68) | 11× (0.92) | 344× (27.6) | - | - | 3.0× (0.24) |
| C14/step/1e-5 | 0.11 | 29× (3.36) | 1.8× (0.21) | 64× (7.41) | 14× (1.65) | 102× (11.7) | 7.4× (0.85) | 13× (1.48) | failed | 9.9× (1.14) | 21× (2.39) | 171× (19.6) | 19× (2.23) | 8.7× (1.01) | failed | over 20 s | 39× (4.53) | 264× (30.3) | 47× (5.43) | 13× (1.44) | 257× (29.5) | - | - | failed |
| C14/gap/1e-3 | 0.054 | 15× (0.80) | 1.8× (0.095) | 12× (0.65) | 11× (0.62) | 67× (3.60) | 15× (0.82) | 20× (1.08) | 3.1× (0.17) | 6.0× (0.32) | 12× (0.63) | 4.9× (0.26) | 11× (0.60) | 9.0× (0.48) | 13× (0.69) | 6.3× (0.34) | 1.6× (0.087) | 26× (1.42) | 9.6× (0.52) | 1.5× (0.083) | 38× (2.07) | - | - | 2.9× (0.15) |
| C14/overlap/1e-3 | 0.081 | 41× (3.35) | 1.8× (0.14) | 12× (0.96) | 11× (0.87) | 76× (6.16) | 6.9× (0.56) | 14× (1.13) | 4.4× (0.35) | 5.3× (0.43) | 8.9× (0.72) | 9.3× (0.75) | 11× (0.90) | 12× (1.00) | 28× (2.26) | 5.6× (0.45) | 48× (3.86) | 92× (7.40) | 47× (3.78) | 15× (1.25) | 218× (17.6) | - | - | 3.1× (0.25) |
| C14/step/1e-3 | 0.11 | 29× (3.24) | 1.8× (0.21) | 10× (1.13) | 13× (1.42) | 87× (9.88) | 7.7× (0.88) | 13× (1.46) | 4.2× (0.47) | 9.7× (1.10) | 13× (1.47) | 318× (36.1) | 13× (1.52) | 9.4× (1.06) | failed | failed | 46× (5.24) | 223× (25.2) | 47× (5.29) | 16× (1.82) | 283× (32.0) | - | - | 3.4× (0.38) |
| C15/plate32 | 2.49 | 3,522× (8,760) | - | over 25 s |  |  |  |  |  |  |  |  | 609× (1,515) |  |  |  |  |  |  |  |  |  |  |  |
| C15/ball | 0.53 | 67× (35.7) | - | 248× (132) | 11× (5.86) | 5,868× (3,124) | 77× (41.2) | 111× (59.0) | 88× (46.6) | wrong | 40× (21.4) | failed | 284× (151) | - | failed | failed | - | - | - | - | - | - | - | - |
| C15/ring | 0.51 | 95× (48.3) | - | 226× (114) | 20× (10.2) | 1,145× (579) | 79× (39.9) | 130× (66.0) | 218× (110) | wrong | 19× (9.85) | - | 119× (60.3) | - | failed | failed | - | over 10 s | - | - | - | - | - | - |
| C15/slab | 3.01 | 24× (71.8) | - | - | - | - | - | - | - | - | - | - | 131× (394) | - | - | - | - | - | - | - | - | - | - | - |
| C15/rounded-block | no function | 4.01 | - | 77.5 | 2.01 | 4,607 | 11.5 | 13.7 | 135 | wrong | 1.94 | - | 22.2 | - | - | - | - | - | - | - | - | - | - | - |
| C15/bracket | no function | 4.74 | - | 53.9 | 1.93 | 434 | 8.75 | failed | failed | wrong | 5.57 | - | 18.8 | - | - | - | - | - | - | - | - | - | - | - |
| C16/mass/plate32 | 0.11 | 721× (77.5) | 25× (2.68), off by 2e-04 | over 25 s |  |  |  |  |  |  |  |  | 5,524× (594) |  |  |  |  |  |  |  |  |  |  |  |
| C16/mass/bracket | no function | 0.71 | - | 0.29 | 23.1 | 29.7 | 23.1 | failed | failed | 434 | wrong | - | 1.31 | - | - | - | - | - | - | - | - | - | - | - |
| C16/points/plate10 | 1.55 | 22,237× (34,544) | 17× (25.9) | over 25 s |  |  |  |  |  |  |  |  | 7,480× (11,620) |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/plate10 | 4.85 | 2,927× (14,188) | 286× (1,384) | over 25 s |  |  |  |  |  |  |  |  | 1,381× (6,693) |  |  |  |  |  |  |  |  |  |  |  |
| C16/points/ring | 2.67 | 1,199× (3,199) | 4.7× (12.6) | 326× (869) |  |  |  |  |  |  |  |  | 3,603× (9,612) |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/ring | 33.5 | 22× (742) | 19× (626) | 32× (1,058) |  |  |  |  |  |  |  |  | 166× (5,580) |  |  |  |  |  |  |  |  |  |  |  |
| C16/points/bracket | no function | 8,325 | - | 450 |  |  |  |  |  |  |  |  | 12,700 |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/bracket | no function | 1,795 | - | 829 |  |  |  |  |  |  |  |  | 5,165 |  |  |  |  |  |  |  |  |  |  |  |
| C17/export | 2.75 | 521× (1,434) | - | over 25 s |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C17/import | 14.7 | 254× (3,736) | - | over 25 s |  |  |  |  |  |  |  |  | 27× (397) |  |  |  |  |  |  |  |  |  |  |  |
| C19/boxes | 0.018 | 64× (1.16) | 2.4× (0.042), off by 4e-12 | 2.3× (0.041) | - | - | 33× (0.59) | - | - | - | - | - | 1.5× (0.028) | - | - | - | - | - | - | - | - | - | - | - |
| C19/boxes/again | 0.014 | 82× (1.15) | 3.1× (0.044), off by 4e-12 | 3.5× (0.049) | - | - | 33× (0.46) | - | - | - | - | - | 2.0× (0.028) | - | - | - | - | - | - | - | - | - | - | - |
| C19/rods | 0.014 | 260× (3.56) | 1,940× (26.6), off by 7e-07 | 7,135× (97.8) | - | - | 2,944× (40.3) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/rods/again | 0.014 | 263× (3.58) | 2,654× (36.1), off by 7e-07 | 445× (6.06) | - | - | 3,798× (51.7) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/rings | 0.020 | 297× (6.05) | over 30 s | 18,305× (373) | - | - | 3,028× (61.8) | - | - | - | - | - | wrong | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C19/rings/again | 0.020 | 321× (6.33) | over 30 s | 1,140× (22.5) | - | - | 2,859× (56.3) | - | - | - | - | - | wrong | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C19/cone-ring | 0.031 | 263× (8.06) | 50,669× (1,556), off by 9e-04 | 14,448× (444) | - | - | 5,118× (157) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/cone-ring/again | 0.024 | 324× (7.78) | 75,496× (1,812), off by 9e-04 | 10,537× (253) | - | - | 6,935× (166) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ball | 0.36 | 7.2× (2.60) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ball/again | 0.089 | 29× (2.61) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ring | 0.38 | 9.6× (3.62) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ring/again | 0.11 | 32× (3.61) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-slab | 3.21 | 11× (36.7) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-slab/again | 2.44 | 18× (44.1) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/plate10-pin | 0.045 | 209× (9.43) | 66,732× (3,016), off by 3e-04 | 7,575× (342) | - | - | over 20 s | - | - | - | - | over 20 s | wrong | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C19/plate10-pin/again | 0.032 | 258× (8.14) | 66,015× (2,079), off by 3e-04 | 1,005× (31.6) | - | - | over 20 s | - | - | - | - | over 20 s | wrong | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C19/plate10-plate10 | 1.31 | 698× (917) | over 30 s | 2,457× (3,227) |  |  |  |  |  |  |  | over 20 s | 17× (22.1) |  |  |  |  |  |  |  |  |  |  |  |
| C19/plate10-plate10/again | 2.11 | 535× (1,130) | over 30 s | over 20 s | - | - | over 20 s | - | - | - | - | over 20 s | 10× (21.9) | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C19/random | 2.97 | wrong | over 30 s | 7,239× (21,468) |  |  |  |  |  |  |  | - | wrong |  |  |  |  |  |  |  |  |  |  |  |
| C20/assembly1000 | 1.16 | 644× (748) | - | over 25 s |  |  |  |  |  |  |  |  | - |  |  |  |  |  |  |  |  |  |  |  |
| C21/block-hole | 0.066 | 18× (1.20) | - | 13× (0.88) | 31× (2.04) | - | 2,385× (158) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C21/torus | 0.092 | 329× (30.3) | - | 1,420× (131) | 62× (5.67) | - | 8,232× (758) | - | - | - | - | - | wrong | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C21/plate32 | 5.69 | 32× (181) | - | over 25 s |  |  |  |  |  |  |  |  | wrong |  |  |  |  |  |  |  |  |  |  |  |
| C21/plate32-across | 1.40 | 78× (109) | - | over 25 s |  |  |  |  |  |  |  |  | wrong |  |  |  |  |  |  |  |  |  |  |  |
| C21/menger2 | 0.47 | 44× (20.8) | - | 443× (210) | 205× (97.0) | - | 406× (192) | - | - | - | - | failed | **0.2×** (0.12) | - | - | - | - | - | - | - | - | - | - | - |
| C21/slab | 0.54 | 82× (44.1) | - | - | - | - | - | - | - | - | - | - | 9.9× (5.31) | - | - | - | - | - | - | - | - | - | - | - |
| C22/block-hole | 0.11 | 34× (3.65) | 28× (2.94), off by 2e-05 | 72× (7.72) | 37× (3.94) | 420× (44.9) | 2,070× (221) | - | - | - | - | - | 34× (3.60) | - | - | - | - | - | - | - | - | - | - | - |
| C22/torus | 0.29 | 108× (31.7) | 114× (33.5), off by 8e-04 | 578× (169) | 31× (8.93) | 1,215× (356) | 3,080× (902) | - | - | - | - | - | 37× (11.0) | - | - | - | - | - | - | - | - | - | - | - |
| C22/plate32 | 9.69 | 86× (832) | 369× (3,577), off by 2e-04 | over 25 s |  |  |  |  |  |  |  |  | 49× (473) |  |  |  |  |  |  |  |  |  |  |  |
| C22/plate32-across | 4.09 | 152× (623) | 142× (580), off by 2e-04 | over 25 s |  |  |  |  |  |  |  |  | 111× (456) |  |  |  |  |  |  |  |  |  |  |  |
| C22/menger2 | 1.84 | 44× (80.5) | 2.7× (4.92) | 215× (394) | 185× (340) | 765× (1,404) | 131× (240) | - | - | - | - | failed | 29× (52.8) | - | - | - | - | - | - | - | - | - | - | - |
| C22/slab | 0.89 | 35× (31.1) | - | - | - | - | - | - | - | - | - | - | 76× (67.7) | - | - | - | - | - | - | - | - | - | - | - |
| C23/H50/build | 1.60 | 371× (592) | 176× (282), off by 7e-06 | 261× (416) | 145× (231) | over 20 s | over 20 s | 361× (577) | over 20 s | 302× (482) | 129× (206) | failed | 142× (227) | over 20 s | failed | failed | over 30 s | over 30 s | over 20 s | over 20 s | over 20 s | - | - | 2,234× (3,565) |
| C23/H50/change | 1.48 | 307× (455) | 215× (318), off by 8e-06 | 370× (548) | 163× (242) | over 20 s | over 20 s | 379× (562) | over 20 s | 577× (855) | 144× (213) | failed | 148× (219) | over 20 s | failed | failed | over 30 s | over 30 s | over 20 s | over 20 s | over 20 s | - | - | 2,690× (3,989) |
| C23/H100/build | 3.54 | 543× (1,924) | 303× (1,073), off by 1e-05 | 787× (2,788) | 417× (1,477) | over 20 s | over 20 s | 1,030× (3,648) | over 20 s | 927× (3,285) | 603× (2,136) | failed | 260× (922) | over 20 s | failed | failed | over 30 s | over 10 s | over 20 s | over 20 s | over 20 s | - | - | over 20 s |
| C23/H100/change | 3.64 | 451× (1,640) | 254× (923), off by 1e-05 | 810× (2,946) | 546× (1,988) | over 20 s | over 20 s | 526× (1,913) | over 20 s | over 20 s | 409× (1,489) | failed | 250× (910) | over 20 s | failed | failed | over 30 s | over 10 s | over 20 s | over 20 s | over 20 s | - | - | over 20 s |
| C23/H200/build | 9.01 | 965× (8,693) | 325× (2,925), off by 3e-05 | over 25 s |  | over 20 s |  |  |  |  |  | failed | 361× (3,254) |  |  |  |  |  |  |  |  |  |  |  |
| C23/H200/change | 8.34 | 748× (6,237) | 433× (3,613), off by 3e-05 | over 25 s |  | over 20 s |  |  |  |  |  | failed | 394× (3,284) |  |  |  |  |  |  |  |  |  |  |  |
| C24/place | 0.057 | 17× (0.93) | 50× (2.81), off by 2e-04 | 2,551× (144) |  |  |  |  |  |  |  |  | 983× (55.6) |  |  |  |  |  |  |  |  |  |  |  |
| C24/mass | 0.033 | 63× (2.12) | 20,168× (674), off by 2e-04 | 131,489× (4,392) |  |  |  |  |  |  |  |  | 44,157× (1,475) |  |  |  |  |  |  |  |  |  |  |  |
| C25/field-box | 0.60 | 60× (35.9) | - | 480× (290) | 2.7× (1.63) | - | - | - | - | - | - | - | 39× (23.3) | - | - | - | - | - | - | - | - | - | - | - |
| C25/field-field | 4.11 | 21× (88.1) | - | 256× (1,054) | **1.3×** (5.19) | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C25/field+field | 4.28 | 21× (88.9) | - | 103× (439) | **1.2×** (5.12) | - | - | - | - | - | - | - | 19× (82.9) | - | - | - | - | - | - | - | - | - | - | - |
| C26/grid3 | 1.78 | 28× (50.0) | 3.3× (5.91) | 30× (54.1) | 124× (220) | 210× (374) | 842× (1,502) | 215× (384) | - | 89× (158) | - | - | 43× (77.2) | - | - | - | - | 240× (428) | 12× (21.9) | **1.1×** (1.95), off by 1e-02 | - | - | - | - |
| C26/grid7x4x4 | 4.17 |  | 2.1× (8.58) | 266× (1,109) | 418× (1,741) | 375× (1,564) | over 20 s | 1,278× (5,329) | - | 184× (767) | - | - | 412× (1,717) | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C26/grid6 | 5.82 | 107× (621) | 8.8× (51.0) | 181× (1,055) | 553× (3,221) | 497× (2,893) | over 20 s | 458× (2,664) | - | 227× (1,322) | - |  | 1,023× (5,959) | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C26/grid10 | 22.1 | 238× (5,264) | 3.2× (71.7) |  |  |  |  |  |  |  |  |  | over 20 s |  |  |  | - |  |  | - |  |  |  |  |
| C26/wall6 | 1.93 | 30× (57.2) | 2.5× (4.84) | 34× (66.4) | 98× (189) | 290× (560) | 266× (514) | 101× (195) | - | 121× (234) | - |  | 38× (74.2) | - | - | - | - | 167× (321) | - | - | - | - | - | - |
| C26/wall20 | 12.0 | 89× (1,066) | 2.5× (29.7) |  |  |  |  |  |  |  |  |  | 772× (9,279) |  |  |  | - |  |  | - |  |  |  |  |
| C27/read/bracket-5 | 0.25 | 28× (7.11) | - | 52× (13.3) | 90× (23.0) | 5,942× (1,509) | 96× (24.3) | 28× (7.18) | - | - | failed |  | 3.7× (0.94) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/bracket-5 | 0.066 | 51× (3.33) | - | 349× (22.9) | 16× (1.03) | 24,535× (1,609) | 1,530× (100) | 28× (1.82) | - | - | failed |  | 24× (1.57) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/bracket-6 | 0.25 | 37× (9.47) | - | 51× (12.9) | 79× (20.0) | over 20 s | 96× (24.2) | 21× (5.35) | - | - | failed |  | 2.7× (0.68) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/bracket-6 | 0.065 | 51× (3.30) | - | 243× (15.8) | 15× (0.95) | over 20 s | 1,380× (89.7) | 28× (1.84) | - | - | failed |  | 22× (1.40) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/wavy-5 | 2.24 | 9.9× (22.1) | - | 28× (61.7) | 33× (74.8) | 119× (266) | over 20 s | 11× (25.5) | - | - | failed |  | **1.0×** (2.19) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/wavy-5 | 0.46 | 53× (24.4) | - | 212× (97.0) | 144× (65.6) | 545× (249) | over 20 s | 50× (23.1) | - | - | failed |  | 255× (116) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/wavy-6 | 2.32 | 14× (33.0) | - | 40× (92.8) | 115× (268) | 182× (423) | over 20 s | 6.6× (15.3) | - | - | failed |  | **1.0×** (2.29) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/wavy-6 | 0.43 | 55× (24.0) | - | 156× (67.7) | 405× (176) | 787× (342) | over 20 s | 33× (14.5) | - | - | failed |  | 284× (124) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C28/crossing | 0.59 | 59× (35.0) | - | - | - | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | 309× (184) | 980× (583) | - |
| C28/roof | 0.69 | 22× (15.1) | - | - | - | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | 209× (145) | 1,084× (752) | - |

## Memory by which the process grows at its peak, on one thread

The first column is Heartwood in MB. The others are factors, with MB in brackets.

| Case | Heartwood | OpenCASCADE 8.0.1 | Manifold 4.0.0 | springrep 2.6.1 | next.BREP 0.40.0 | SolidCraft 0.69.1 (solidcore) | arris 0.15.0 | cad-kernel 0.42.1 | anvil-brep 0.2.0 | SMLib (smlib-rs) | remus 2026.2.2 | keel 0.1 (f8b68bb) | brepkit 4.12.12 | vcad-kernel 0.10.0 | truck (32d7780) | monstertruck 0.4.3 | CGAL 6.2.1 corefinement | CGAL 6.2.1 Nef polyhedra | geogram 1.10.2 | Cherchi et al. (7bd6c26) | libigl 2.6.3 | SISL 4.7 (3eab298) | GoTools 5.0 (084589a) | SolveSpace (1afc496) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| C1 | 0.025 | 19× (0.48) | 0.25 | 0.14 | 0.049 | 36× (0.89) | 209× (5.13) | 22× (0.54) | 0.14 | 0.086 | 0.020 | 42× (1.03) | 0.23 | 47× (1.16) | failed | 110× (2.70) | 69× (1.70) | 96× (2.35) | 54× (1.31) | 4,842× (119) | 197× (4.83) | - | - | 0.20 |
| C2 | 0.025 | 33× (0.82) | 0.012 | 11× (0.28) | 26× (0.65) | 49× (1.20) | 0.13 | 0.000 | 0.000 | 14× (0.35) | 13× (0.32) | 0.14 | 0.20 | 0.029 | 0.000 | 0.12 | 0.012 | 0.22 | 0.029 | 4,792× (118) | 0.000 | - | - | 0.16 |
| C3 | 0.029 | 17× (0.49) | 0.000 | 0.16 | 21× (0.60) | 29× (0.83) | 0.074 | 0.025 | 0.000 | 13× (0.39) | 0.24 | 0.14 | 0.16 | 0.025 | failed | failed | 0.020 | 0.25 | 0.020 | wrong | 0.070 | - | - | 0.086 |
| C4/N4/seq | 0.094 | 8.6× (0.81) | 60× (5.66) | 16× (1.53) | 15× (1.45) | 42× (3.92) | over 20 s | 19× (1.83) | 7.1× (0.67) | 8.5× (0.80) | 12× (1.09) | 88× (8.26) | 16× (1.52) | 97× (9.12) | failed | over 45 s | 402× (37.9) | over 30 s | over 45 s | over 45 s | over 45 s | - | - | 43× (4.02) |
| C4/N4/multi | 0.16 | 17× (2.61) | 43× (6.62) | 4.9× (0.77) | 16× (2.54) | 13× (1.99) | 218× (33.9) | 13× (2.00) | - | 24× (3.81) | 9.3× (1.45) | 47× (7.26) | 8.0× (1.25) | - | - | - | - | 384× (59.8) | 148× (23.1) | over 20 s | - | - | - | - |
| C4/N10/seq | 0.43 | 6.6× (2.83) | 71× (30.6) | 18× (7.63) | 54× (23.3) | over 45 s | over 45 s | 13× (5.50) | over 20 s | 9.4× (4.05) | 54× (23.1) | over 45 s | 32× (13.9) | over 45 s | failed | failed | over 45 s | over 45 s | over 45 s | over 45 s | over 45 s | - | - | over 45 s |
| C4/N10/multi | 1.29 | 12× (14.8) | 30× (38.5) | 3.6× (4.69) | 16× (20.5) | 6.9× (8.93) | over 20 s | 32× (40.8) | - | 18× (23.1) | 4.5× (5.75) | over 45 s | 3.5× (4.56) | - | - | - | - | over 45 s | - | - | - | - | - | - |
| C4/N32/seq | 3.98 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C4/N32/multi | 12.4 | 12× (149) |  |  |  |  |  |  |  |  |  |  | 3.0× (36.6) |  |  |  |  |  |  |  |  |  |  |  |
| C5 | 0.17 | 103× (17.8) |  |  |  |  |  |  |  |  |  |  | 131× (22.5) |  |  |  |  |  |  |  |  |  |  |  |
| C6/common | 0.025 | 32× (0.78) | 45× (1.11) | 0.090 | 268× (6.59) | 41× (1.02) | 408× (10.0) | 0.23 | 12× (0.28) | 17× (0.43) | 32× (0.78) | failed | 49× (1.20) | 11× (0.27) | failed | failed | 123× (3.02) | 179× (4.41) | 71× (1.74) | 4,888× (120) | 410× (10.1) | - | - | 0.23 |
| C6/fuse | 0.025 | 29× (0.72) | 65× (1.59) | 0.070 | 296× (7.28) | 32× (0.78) | 399× (9.80) | 0.029 | 12× (0.30) | 16× (0.39) | 40× (0.98) | failed | 49× (1.20) | wrong | failed | failed | 134× (3.30) | 284× (6.99) | 87× (2.14) | 4,888× (120) | 406× (9.98) | - | - | 0.17 |
| C7 | 0.049 | 18× (0.91) | 25× (1.21) | 19× (0.93) | 338× (16.6) | 50× (2.47) | 136× (6.71) | 0.098 | 25× (1.22) | 13× (0.65) | 9.9× (0.49) | failed | 9.7× (0.48) | 51× (2.51) | failed | 87× (4.28) | 52× (2.54) | 124× (6.12) | 35× (1.72) | 2,437× (120) | 169× (8.31) | - | - | 0.090 |
| C8/sphere-box | 0.025 | 31× (0.77) | 98× (2.40) | 0.078 | 101× (2.49) | 45× (1.10) | 43× (1.06) | 0.090 | 0.045 | 0.082 | 24× (0.59) | failed | 13× (0.31) | wrong | failed | failed | 269× (6.61) | 2,961× (72.8) | 246× (6.06) | 5,412× (133) | 1,215× (29.9) | - | - | 12× (0.29) |
| C8/sphere+sphere | 0.025 | 19× (0.48) | 180× (4.42) | 0.049 | 0.061 | 45× (1.11) | 148× (3.63) | 0.070 | 0.025 | over 20 s | 39× (0.95) | failed | 30× (0.74) | 22× (0.54) | failed | failed | 457× (11.2) | over 30 s | 462× (11.4) | wrong | 2,482× (61.0) | - | - | 28× (0.69) |
| C8/cone-cylinder | 0.025 | 62× (1.53) | 23× (0.57) | 46× (1.14) | 273× (6.72) | 92× (2.27) | 326× (8.01) | 0.22 | 36× (0.87) | 25× (0.61) | 35× (0.87) | failed | 16× (0.40) | 100× (2.47) | failed | 494× (12.1) | 94× (2.30) | 193× (4.74) | 66× (1.63) | 4,886× (120) | 354× (8.71) | - | - | 11× (0.27) |
| C8/torus-box | 0.025 | 18× (0.43) | 281× (6.91) | 0.074 | 370× (9.09) | 104× (2.55) | 75× (1.84) | 0.061 | 0.23 | over 20 s | 0.18 | wrong | 11× (0.27) | wrong | failed | failed | 444× (10.9) | 5,202× (128) | 529× (13.0) | 6,072× (149) | 2,459× (60.4) | - | - | 31× (0.76) |
| C8/torus*cylinder | 0.053 | 15× (0.78) | 31× (1.65) | 17× (0.91) | 204× (10.8) | 92× (4.92) | 78× (4.18) | 0.21 | 24× (1.29) | 16× (0.84) | 14× (0.72) | wrong | 7.8× (0.41) | wrong | failed | failed | 119× (6.32) | 489× (26.0) | 246× (13.1) | 2,821× (150) | 1,199× (63.9) | - | - | 14× (0.77) |
| C9/L1/seq | 0.078 | 18× (1.41) | 0.078 | 10× (0.78) | 36× (2.79) | 48× (3.75) | 4.3× (0.33) | 11× (0.85) | 4.1× (0.32) | 11× (0.87) | 18× (1.43) | 12× (0.94) | 13× (1.04) | 15× (1.16) | failed | failed | over 45 s | 8.7× (0.68) | 0.17 | failed | 14× (1.09) | - | - | 10× (0.79) |
| C9/L1/multi | 0.053 | 34× (1.81) | 0.061 | 18× (0.96) | 56× (2.97) | 52× (2.77) | 6.7× (0.36) | 12× (0.66) | - | 17× (0.91) | 31× (1.66) | 18× (0.94) | 16× (0.84) | - | - | - | - | 13× (0.71) | 0.14 | 2,213× (118) | - | - | - | - |
| C9/L2/seq | 2.45 | 2.6× (6.47) | **0.4×** (0.87) | 4.7× (11.6) | 8.5× (20.8) | 14× (35.5) | 2.0× (5.02) | 2.7× (6.65) | **1.1×** (2.60) | 3.8× (9.40) | 7.8× (19.0) | failed | 4.6× (11.3) | 7.0× (17.2) | failed | failed | over 45 s | 3.9× (9.63) | **0.6×** (1.41) | failed | 6.4× (15.7) | - | - | 4.2× (10.3) |
| C9/L2/multi | 2.97 | 10× (30.8) | **0.5×** (1.58) | 4.0× (11.8) | 6.9× (20.6) | 7.6× (22.6) | **1.4×** (4.29) | 21× (61.4) | - | wrong | 4.7× (13.9) | failed | 2.6× (7.71) | - | - | - | - | 3.3× (9.87) | **0.8×** (2.41) | 40× (120) | - | - | - | - |
| C9/L3/seq | 17.6 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C9/L3/multi | 37.6 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C10/tangent-hole | 0.029 | 27× (0.77) | 9.9× (0.28) | 0.17 | 42× (1.19) | 21× (0.61) | failed | 0.082 | - | 0.13 | failed | failed | 13× (0.37) | wrong | failed | failed | failed | 82× (2.34) | 41× (1.18) | 4,149× (119) | 170× (4.88) | - | - | 0.11 |
| C10/tangent-boss | 0.029 | 15× (0.43) | 0.20 | 0.16 | 18× (0.52) | 34× (0.98) | 93× (2.65) | 0.061 | 0.057 | 0.14 | 9.9× (0.28) | failed | 9.4× (0.27) | wrong | failed | failed | 35× (1.01) | 50× (1.44) | 34× (0.97) | wrong | 103× (2.95) | - | - | 0.11 |
| C10/cyl+cyl-tangent | 0.025 | 19× (0.47) | 14× (0.36) | 0.070 | 25× (0.61) | 30× (0.75) | 379× (9.31) | 0.20 | 0.045 | 0.070 | 0.025 | failed | 0.025 | 67× (1.64) | failed | failed | 16× (0.38) | 89× (2.18) | 43× (1.06) | 58× (1.43) | 119× (2.93) | - | - | 0.23 |
| C10/cyl-cyl-inner-tangent | 0.025 | 15× (0.37) | 20× (0.50) | 0.066 | 84× (2.07) | 35× (0.86) | failed | 0.25 | - | 0.094 | failed | failed | wrong | wrong | failed | failed | failed | 140× (3.43) | 99× (2.43) | 4,875× (120) | 373× (9.18) | - | - | failed |
| C10/coincident-wall | 0.000 | 503,808× (0.50) | 876,544× (0.88) | 0.14 | 720,896× (0.72) | 692,224× (0.69) | 4,870,144× (4.87) | 0.070 | 0.082 | 0.14 | 270,336× (0.27) | 1,982,464× (1.98) | 16,384,000× (16.4) | 1,466,368× (1.47) | failed | failed | 3,477,504× (3.48) | 3,223,552× (3.22) | 1,507,328× (1.51) | 120,627,200× (121) | 11,554,816× (11.6) | - | - | 413,696× (0.41) |
| C10/same-hole-again | 0.000 | 430,080× (0.43) | 0.17 | 0.18 | 626,688× (0.63) | 913,408× (0.91) | 3,182,592× (3.18) | 0.061 | 0.20 | 253,952× (0.25) | 286,720× (0.29) | 1,069,056× (1.07) | 22,433,792× (22.4) | 1,298,432× (1.30) | failed | failed | 3,207,168× (3.21) | 2,355,200× (2.36) | 1,171,456× (1.17) | over 20 s | 13,213,696× (13.2) | - | - | failed |
| C11/fillet-box12 | no function | 0.15 | - | 0.67 | 1.51 | 4.71 | 0.12 | 0.020 | wrong | 1.40 | 0.54 | - | 0.26 | 1.69 | - | - | - | - | - | - | - | - | - | - |
| C11/bracket-fillet1 | no function | 0.070 | - | 0.14 | 0.49 | 2.25 | 0.65 | 0.45 | 0.066 | 0.45 | 0.12 | - | 0.20 | - | - | - | - | - | - | - | - | - | - | - |
| C11/bracket-fillet2 | no function | 0.27 | - | 0.27 | 2.35 | 3.04 | 2.47 | failed | failed | 1.14 | wrong | - | 0.37 | - | - | - | - | - | - | - | - | - | - | - |
| C11/chamfer-box12 | no function | 0.057 | - | 1.46 | wrong | 3.69 | 0.12 | - | 1.60 | 1.74 | 0.20 | - | failed | 0.008 | - | - | - | - | - | - | - | - | - | - |
| C12 | no function | 0.45 | - | 0.14 | 1.81 | 1.56 | 0.082 | 1.47 | 0.14 | 0.62 | 0.086 | - | 0.012 | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab-box | 0.21 | 14× (3.08) | - | - | - | - | - | - | - | - | - | - | 5.1× (1.08) | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab-slab | 0.47 | 21× (9.76) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab+slab | 0.47 | 21× (9.72) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab*slab | 0.46 | 21× (9.71) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C14/gap/1e-9 | 0.025 | 27× (0.66) | 0.000 | 12× (0.29) | 17× (0.43) | 28× (0.69) | 0.098 | 0.074 | 0.070 | 11× (0.27) | 0.20 | 0.10 | 0.004 | 0.033 | 0.025 | 0.000 | 0.012 | 11× (0.26) | 0.033 | 0.045 | 0.041 | - | - | 0.086 |
| C14/overlap/1e-9 | 0.025 | 23× (0.56) | 0.012 | 12× (0.31) | 16× (0.39) | 24× (0.60) | 0.11 | 0.070 | 0.070 | 12× (0.28) | 0.16 | 0.10 | 0.049 | 0.020 | failed | 0.074 | 0.025 | 12× (0.30) | 0.057 | 4,792× (118) | 0.082 | - | - | 0.086 |
| C14/step/1e-9 | 0.025 | 26× (0.65) | 0.000 | 12× (0.30) | 34× (0.85) | 50× (1.24) | 0.13 | 0.22 | 0.008 | 15× (0.36) | 19× (0.47) | 0.21 | 0.19 | 0.045 | failed | over 45 s | 0.037 | 14× (0.35) | 0.078 | 4,794× (118) | 0.21 | - | - | 0.22 |
| C14/gap/1e-7 | 0.025 | 23× (0.57) | 0.000 | 14× (0.34) | 18× (0.43) | 28× (0.68) | failed | 0.078 | 0.008 | 0.18 | 0.16 | 0.049 | 0.14 | 0.033 | 0.033 | 0.045 | 0.012 | 10× (0.25) | 0.033 | 0.045 | 0.020 | - | - | 0.086 |
| C14/overlap/1e-7 | 0.025 | 19× (0.47) | 0.000 | 11× (0.27) | 17× (0.43) | 22× (0.53) | 0.082 | 0.090 | 0.000 | 12× (0.28) | 14× (0.35) | 0.090 | 0.004 | 0.025 | failed | 0.074 | 0.029 | 13× (0.32) | 0.074 | 4,792× (118) | 0.13 | - | - | 0.14 |
| C14/step/1e-7 | 0.053 | 10× (0.54) | 0.012 | 5.6× (0.30) | 34× (1.81) | 25× (1.34) | failed | 0.14 | 0.070 | 6.8× (0.36) | failed | 0.17 | 0.16 | 0.045 | failed | over 45 s | 0.049 | 7.4× (0.39) | 0.13 | 2,212× (118) | 0.23 | - | - | 0.22 |
| C14/gap/1e-5 | 0.025 | 0.20 | 0.000 | 12× (0.31) | 16× (0.39) | 28× (0.68) | 0.15 | 0.066 | failed | 12× (0.30) | 0.20 | 0.11 | 0.004 | 0.000 | 0.033 | 0.000 | 0.012 | 10× (0.26) | 0.033 | 0.057 | 0.045 | - | - | 0.078 |
| C14/overlap/1e-5 | 0.025 | 31× (0.77) | 0.000 | 0.18 | 17× (0.43) | 26× (0.64) | 0.13 | 0.14 | 0.000 | 11× (0.26) | 12× (0.28) | 0.11 | 0.004 | 0.045 | 0.11 | 0.074 | 0.033 | 13× (0.32) | 0.070 | 4,793× (118) | 0.12 | - | - | 0.15 |
| C14/step/1e-5 | 0.025 | 25× (0.62) | 0.012 | 15× (0.38) | 62× (1.52) | 56× (1.37) | 0.17 | 0.14 | failed | 15× (0.36) | 26× (0.63) | 0.14 | 20× (0.49) | 0.049 | failed | over 45 s | 0.045 | 13× (0.33) | 0.098 | 4,792× (118) | 0.14 | - | - | failed |
| C14/gap/1e-3 | 0.025 | 0.18 | 0.000 | 14× (0.33) | 0.000 | 28× (0.70) | 0.16 | 0.090 | 0.000 | 12× (0.30) | 0.22 | 0.090 | 0.17 | 0.000 | 0.000 | 0.037 | 0.012 | 0.21 | 0.041 | 0.045 | 0.045 | - | - | 0.078 |
| C14/overlap/1e-3 | 0.025 | 31× (0.77) | 0.000 | 0.17 | 32× (0.78) | 33× (0.80) | 0.13 | 0.066 | 0.070 | 12× (0.30) | 10× (0.26) | 0.057 | 0.14 | 0.045 | 0.078 | 0.053 | 0.025 | 12× (0.29) | 0.078 | 4,791× (118) | 0.13 | - | - | 0.16 |
| C14/step/1e-3 | 0.025 | 28× (0.70) | 0.029 | 16× (0.39) | 44× (1.08) | 47× (1.16) | 0.15 | 16× (0.41) | 0.008 | 16× (0.38) | 0.21 | 0.23 | 0.17 | 0.033 | failed | failed | 0.066 | 17× (0.42) | 0.066 | 4,794× (118) | 10× (0.26) | - | - | 0.21 |
| C15/plate32 | 16.1 | 84× (1,357) |  |  |  |  |  |  |  |  |  |  | 3.1× (49.8) |  |  |  |  |  |  |  |  |  |  |  |
| C15/ball | 1.00 | 14× (14.1) | - | 5.6× (5.57) | 4.8× (4.80) | 7.9× (7.91) | 3.3× (3.32) | 2.6× (2.63) | **1.2×** (1.22) | wrong | 6.9× (6.86) | failed | 8.9× (8.85) | - | failed | failed | - | - | - | - | - | - | - | - |
| C15/ring | 1.03 | 16× (16.7) | - | 5.3× (5.45) | 20× (20.9) | 8.8× (9.12) | 1.7× (1.79) | 3.0× (3.10) | 2.6× (2.71) | wrong | 6.6× (6.80) | - | 6.1× (6.27) | - | failed | failed | - | - | - | - | - | - | - | - |
| C15/slab | 1.58 | 12× (18.5) | - | - | - | - | - | - | - | - | - | - | 6.1× (9.58) | - | - | - | - | - | - | - | - | - | - | - |
| C15/rounded-block | no function | 7.63 | - | 1.04 | 2.42 | 7.45 | 0.77 | 1.16 | 2.85 | wrong | 1.79 | - | 1.34 | - | - | - | - | - | - | - | - | - | - | - |
| C15/bracket | no function | 8.53 | - | 0.95 | 2.05 | 4.34 | 0.44 | failed | failed | wrong | 1.93 | - | 1.38 | - | - | - | - | - | - | - | - | - | - | - |
| C16/mass/plate32 | 0.004 | 0.000 |  |  |  |  |  |  |  |  |  |  | 206× (0.84) |  |  |  |  |  |  |  |  |  |  |  |
| C16/mass/bracket | no function | 0.000 | - | 0.037 | 0.000 | 0.20 | 0.000 | failed | failed | 0.000 | wrong | - | 0.000 | - | - | - | - | - | - | - | - | - | - | - |
| C16/points/plate10 | 3.76 | over 55 s |  |  |  |  |  |  |  |  |  |  | **0.1×** (0.27) |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/plate10 | 19.2 | over 55 s |  |  |  |  |  |  |  |  |  |  | **0.0×** (0.20) |  |  |  |  |  |  |  |  |  |  |  |
| C16/points/ring | 4.11 | **0.0×** (0.14) |  |  |  |  |  |  |  |  |  |  | **0.0×** (0.074) |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/ring | 11.3 | **0.0×** (0.27) |  |  |  |  |  |  |  |  |  |  | **0.0×** (0.000) |  |  |  |  |  |  |  |  |  |  |  |
| C16/points/bracket | no function | 0.14 |  |  |  |  |  |  |  |  |  |  | 0.070 |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/bracket | no function | 0.14 |  |  |  |  |  |  |  |  |  |  | 0.057 |  |  |  |  |  |  |  |  |  |  |  |
| C17/export | 5.68 | 6.0× (34.3) |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C17/import | 7.25 | 4.1× (29.8) |  |  |  |  |  |  |  |  |  |  | 1.9× (13.7) |  |  |  |  |  |  |  |  |  |  |  |
| C19/boxes | 0.025 | 0.074 | 0.000 | 0.037 | - | - | 62× (1.54) | - | - | - | - | - | 0.000 | - | - | - | - | - | - | - | - | - | - | - |
| C19/boxes/again | 0.000 | 0.037 | 0.000 | 0.037 | - | - | 1,437,696× (1.44) | - | - | - | - | - | 0.000 | - | - | - | - | - | - | - | - | - | - | - |
| C19/rods | 0.000 | 0.020 | 0.000 | 360,448× (0.36) | - | - | 6,033,408× (6.03) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/rods/again | 0.000 | 0.057 | 0.000 | 0.14 | - | - | 5,505,024× (5.51) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/rings | 0.025 | 0.000 | over 40 s | 405× (9.97) | - | - | 19× (0.48) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/rings/again | 0.000 | 0.000 | over 40 s | 0.23 | - | - | 405,504× (0.41) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/cone-ring | 0.000 | 0.000 | 0.21 | 7,540,736× (7.54) | - | - | 3,809,280× (3.81) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/cone-ring/again | 0.000 | 0.000 | 0.21 | 3,690,496× (3.69) | - | - | 3,416,064× (3.42) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ball | 0.17 | 6.5× (1.12) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ball/again | 0.000 | 1,003,520× (1.00) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ring | 0.17 | 5.0× (0.85) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ring/again | 0.000 | 696,320× (0.70) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-slab | 0.41 | 3.6× (1.47) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-slab/again | 0.000 | 1,331,200× (1.33) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/plate10-pin | 0.000 | 0.14 | 2,576,384× (2.58) | 9,646,080× (9.65) | - | - | over 20 s | - | - | - | - | over 45 s | wrong | - | - | - | - | over 45 s | - | - | - | - | - | - |
| C19/plate10-pin/again | 0.000 | 0.14 | 2,592,768× (2.59) | 712,704× (0.71) | - | - | over 20 s | - | - | - | - | over 45 s | wrong | - | - | - | - | over 45 s | - | - | - | - | - | - |
| C19/plate10-plate10 | 0.033 | 0.008 |  |  |  |  |  |  |  |  |  | over 45 s | 17× (0.54) |  |  |  |  |  |  |  |  |  |  |  |
| C19/plate10-plate10/again | 0.037 | 0.16 | over 40 s | over 20 s | - | - | over 45 s | - | - | - | - | over 45 s | 0.037 | - | - | - | - | over 45 s | - | - | - | - | - | - |
| C19/random | 0.53 | wrong |  |  |  |  |  |  |  |  |  | - | wrong |  |  |  |  |  |  |  |  |  |  |  |
| C20/assembly1000 | 1.88 | **0.2×** (0.35) |  |  |  |  |  |  |  |  |  |  | - |  |  |  |  |  |  |  |  |  |  |  |
| C21/block-hole | 0.000 | 475,136× (0.48) | - | 0.17 | 1,974,272× (1.97) | - | 8,892,416× (8.89) | - | - | - | - | - | wrong | - | failed | - | - | - | - | - | - | - | - | - |
| C21/torus | 0.025 | 39× (0.97) | - | 51× (1.25) | 854× (21.0) | - | 383× (9.41) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C21/plate32 | 2.94 | 4.8× (14.2) |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C21/plate32-across | 0.36 | 42× (15.2) |  |  |  |  |  |  |  |  |  |  | wrong |  |  |  |  |  |  |  |  |  |  |  |
| C21/menger2 | 0.52 | **1.3×** (0.68) | - | 12× (6.37) | 17× (9.01) | - | 5.6× (2.87) | - | - | - | - | failed | **0.0×** (0.016) | - | - | - | - | - | - | - | - | - | - | - |
| C21/slab | 0.15 | 18× (2.59) | - | - | - | - | - | - | - | - | - | - | 4.5× (0.66) | - | - | - | - | - | - | - | - | - | - | - |
| C22/block-hole | 0.025 | 31× (0.76) | 16× (0.39) | 0.23 | 116× (2.84) | 59× (1.46) | 203× (4.98) | - | - | - | - | - | 22× (0.54) | - | failed | - | - | - | - | - | - | - | - | - |
| C22/torus | 0.14 | 6.8× (0.97) | 70× (10.0) | 12× (1.79) | 141× (20.3) | 64× (9.23) | 53× (7.64) | - | - | - | - | - | 6.1× (0.88) | - | - | - | - | - | - | - | - | - | - | - |
| C22/plate32 | 7.33 | 5.2× (38.2) |  |  |  |  |  |  |  |  |  |  | 4.3× (31.3) |  |  |  |  |  |  |  |  |  |  |  |
| C22/plate32-across | 1.96 | 11× (21.9) |  |  |  |  |  |  |  |  |  |  | 12× (24.0) |  |  |  |  |  |  |  |  |  |  |  |
| C22/menger2 | 1.25 | **1.0×** (1.30) | **0.4×** (0.56) | 5.6× (7.05) | 8.6× (10.7) | 28× (35.6) | **1.5×** (1.85) | - | - | - | - | failed | 4.5× (5.58) | - | - | - | - | - | - | - | - | - | - | - |
| C22/slab | 0.13 | 21× (2.79) | - | - | - | - | - | - | - | - | - | - | 5.1× (0.66) | - | - | - | - | - | - | - | - | - | - | - |
| C23/H50/build | 0.48 | 4.5× (2.17) | 25× (11.9) | 10× (4.92) | 21× (10.2) | over 45 s | over 20 s | 8.4× (4.04) | over 20 s | 5.8× (2.79) | 24× (11.4) | failed | 12× (5.70) | over 45 s | failed | failed | - | over 45 s | over 45 s | failed | over 45 s | - | - | 4.8× (2.28) |
| C23/H50/change | 0.41 | 5.3× (2.16) | 30× (12.2) | 12× (4.94) | 24× (9.92) | over 45 s | over 20 s | 9.0× (3.68) | over 20 s | 6.2× (2.54) | 26× (10.6) | failed | 14× (5.87) | over 45 s | failed | failed | - | over 45 s | failed | failed | over 45 s | - | - | 25× (10.3) |
| C23/H100/build | 0.78 | 4.0× (3.12) | 28× (22.0) | 12× (9.18) | 24× (18.7) | over 45 s | over 45 s | 7.3× (5.72) | over 20 s | 8.2× (6.41) | 41× (31.7) | failed | 22× (17.1) | over 45 s | failed | failed | - | over 45 s | over 45 s | failed | over 45 s | - | - | over 20 s |
| C23/H100/change | 0.84 | 4.0× (3.40) | 28× (23.6) | 11× (8.87) | 20× (17.0) | over 45 s | over 45 s | 6.6× (5.53) | over 20 s | over 20 s | 37× (31.3) | failed | 20× (16.7) | over 45 s | failed | failed | - | over 45 s | failed | failed | over 45 s | - | - | over 20 s |
| C23/H200/build | 1.58 | 4.4× (6.90) |  |  |  | over 45 s |  |  |  |  |  | failed | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C23/H200/change | 1.48 | over 55 s |  |  |  | over 45 s |  |  |  |  |  | failed | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C24/place | 0.41 | **0.0×** (0.000) |  |  |  |  |  |  |  |  |  |  | 75× (30.9) |  |  |  |  |  |  |  |  |  |  |  |
| C24/mass | 0.000 | 0.000 |  |  |  |  |  |  |  |  |  |  | 0.012 |  |  |  |  |  |  |  |  |  |  |  |
| C25/field-box | 0.13 | 22× (2.91) | - | 34× (4.50) | 24× (3.10) | - | - | - | - | - | - | - | 7.1× (0.93) | - | - | - | - | - | - | - | - | - | - | - |
| C25/field-field | 0.31 | 39× (12.3) | - | 30× (9.30) | 24× (7.41) | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C25/field+field | 0.32 | 38× (12.3) | - | 25× (7.92) | 34× (10.8) | - | - | - | - | - | - | - | 28× (8.88) | - | - | - | - | - | - | - | - | - | - | - |
| C26/grid3 | 0.97 | 7.3× (7.12) | **0.4×** (0.34) | 1.8× (1.78) | 5.3× (5.14) | 7.3× (7.14) | 5.3× (5.14) | 5.0× (4.89) | - | 1.9× (1.84) | - | - | 3.5× (3.38) | - | - | - | - | **0.9×** (0.86) | **0.1×** (0.13) | **0.2×** (0.23) | - | - | - | - |
| C26/grid7x4x4 | 1.99 | 21× (41.1) | **0.5×** (0.93) | 3.0× (5.89) | 11× (21.9) | 10× (20.4) | over 45 s | 11× (21.6) | - | 3.0× (5.98) | - | - | 7.8× (15.5) | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C26/grid6 | 2.87 | 30× (86.3) | **0.6×** (1.63) | 3.3× (9.46) | 14× (39.8) | 14× (39.9) | over 45 s | 18× (52.7) | - | 4.0× (11.5) | - | - | 10× (29.1) | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C26/grid10 | 7.86 | 78× (615) |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C26/wall6 | 1.18 | 7.7× (9.13) | **0.4×** (0.46) | 2.7× (3.16) | 8.7× (10.3) | 6.6× (7.84) | 2.5× (3.00) | 3.6× (4.29) | - | 1.9× (2.22) | - | - | 1.6× (1.88) | - | - | - | - | **0.8×** (0.93) | - | - | - | - | - | - |
| C26/wall20 | 4.87 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C27/read/bracket-5 | 0.12 | 6.8× (0.84) | - | 13× (1.63) | 15× (1.86) | 51× (6.30) | 2.5× (0.31) | 3.9× (0.48) | - | - | failed | failed | 0.20 | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/bracket-5 | 0.000 | 475,136× (0.48) | - | 1,167,360× (1.17) | 3,244,032× (3.24) | 3,129,344× (3.13) | 7,188,480× (7.19) | 0.18 | - | - | failed | failed | 0.11 | over 45 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/bracket-6 | 0.13 | 6.0× (0.77) | - | 14× (1.72) | 15× (1.86) | over 45 s | 2.5× (0.32) | 3.9× (0.50) | - | - | failed | failed | 0.000 | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/bracket-6 | 0.000 | 475,136× (0.48) | - | 1,138,688× (1.14) | 2,367,488× (2.37) | over 45 s | 7,135,232× (7.14) | 0.19 | - | - | failed | failed | 0.16 | over 45 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/wavy-5 | 0.49 | 4.5× (2.20) | - | 8.1× (3.95) | 9.4× (4.56) | 14× (6.98) | over 20 s | 5.1× (2.47) | - | - | failed | failed | 2.1× (1.01) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/wavy-5 | 0.066 | 44× (2.90) | - | 45× (2.97) | 484× (31.7) | 77× (5.07) | over 20 s | 0.19 | - | - | failed | failed | 45× (2.98) | over 45 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/wavy-6 | 0.50 | 4.2× (2.10) | - | 7.3× (3.67) | 12× (5.87) | 13× (6.34) | over 20 s | 4.9× (2.49) | - | - | failed | failed | 1.8× (0.91) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/wavy-6 | 0.066 | 41× (2.66) | - | 42× (2.74) | 629× (41.3) | 52× (3.41) | over 20 s | 0.16 | - | - | failed | failed | 43× (2.84) | over 45 s | - | - | - | - | - | - | - | - | - | - |
| C28/crossing | 0.30 | 5.5× (1.65) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C28/roof | 0.29 | 4.8× (1.38) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |

## Memory that a result adds while the solids that it came from are still there

The first column is Heartwood in kB. The others are factors, with kB in brackets.

| Case | Heartwood | OpenCASCADE 8.0.1 | Manifold 4.0.0 | springrep 2.6.1 | next.BREP 0.40.0 | SolidCraft 0.69.1 (solidcore) | arris 0.15.0 | cad-kernel 0.42.1 | anvil-brep 0.2.0 | SMLib (smlib-rs) | remus 2026.2.2 | keel 0.1 (f8b68bb) | brepkit 4.12.12 | vcad-kernel 0.10.0 | truck (32d7780) | monstertruck 0.4.3 | CGAL 6.2.1 corefinement | CGAL 6.2.1 Nef polyhedra | geogram 1.10.2 | Cherchi et al. (7bd6c26) | libigl 2.6.3 | SISL 4.7 (3eab298) | GoTools 5.0 (084589a) | SolveSpace (1afc496) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| C1 | 4.67 | **0.9×** (3.99) | 24× (113) | 4.7× (22.0) | 6.4× (30.1) | 30× (140) | **0.5×** (2.45) | 1.9× (8.89) | **1.1×** (4.96) | 14× (63.3) | 2.8× (12.9) | 7.2× (33.9) | **1.4×** (6.66) | 21× (97.9) | failed | 12× (53.9) | 18× (83.2) | 415× (1,938) | 82× (383) | 5.4× (25.3) | 8.1× (37.8) | - | - | 29× (134) |
| C2 | 17.6 | **0.6×** (11.0) | **0.5×** (8.90) | 2.5× (44.0) | 2.4× (42.3) | 15× (267) | **0.4×** (7.40) | **1.0×** (17.0) | **0.5×** (9.44) | 5.9× (103) | 1.6× (28.2) | 3.2× (56.5) | **0.7×** (13.2) | **1.0×** (18.4) | **0.7×** (13.0) | **1.5×** (25.9) | **0.2×** (4.12) | 8.3× (146) | **0.7×** (12.4) | **0.1×** (0.97) | **0.1×** (1.42) | - | - | 7.7× (136) |
| C3 | 8.59 | **0.5×** (4.15) | **0.8×** (7.20) | 3.7× (31.7) | 4.5× (38.3) | 21× (181) | **0.6×** (5.29) | 1.9× (15.9) | **1.0×** (8.99) | 14× (118) | 3.2× (27.3) | 5.7× (49.3) | 1.6× (13.9) | 2.0× (16.8) | failed | failed | **0.5×** (3.87) | 14× (121) | **1.4×** (12.2) | wrong | **0.1×** (1.27) | - | - | 15× (133) |
| C4/N4/seq | 33.2 | **1.3×** (44.8) | 53× (1,752) | 11× (364) | 4.1× (135) | 23× (766) | over 20 s | **1.1×** (36.2) | **0.6×** (19.2) | 8.5× (283) | 16× (515) | 4.3× (143) | 7.7× (256) | 23× (764) | failed | over 45 s | 65× (2,162) | over 30 s | over 45 s | over 45 s | over 45 s | - | - | 39× (1,293) |
| C4/N4/multi | 33.2 | **1.3×** (44.8) | 53× (1,755) | 4.6× (151) | 4.3× (144) | 23× (758) | **1.0×** (33.1) | **1.1×** (35.4) | - | 9.5× (315) | 3.6× (120) | 4.3× (143) | **1.0×** (32.5) | - | - | - | - | 878× (29,158) | 183× (6,089) | over 20 s | - | - | - | - |
| C4/N10/seq | 197 | **1.4×** (273) | 56× (10,948) | 13× (2,582) | 3.7× (726) | over 45 s | over 45 s | **1.0×** (192) | over 20 s | 7.7× (1,516) | 82× (16,105) | over 45 s | 44× (8,669) | over 45 s | failed | failed | over 45 s | over 45 s | over 45 s | over 45 s | over 45 s | - | - | over 45 s |
| C4/N10/multi | 197 | **1.4×** (273) | 55× (10,948) | 4.8× (946) | 4.3× (841) | 20× (3,950) | over 20 s | **0.9×** (186) | - | 8.7× (1,725) | 3.0× (593) | over 45 s | **0.9×** (172) | - | - | - | - | over 45 s | - | - | - | - | - | - |
| C4/N32/seq | 1,994 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C4/N32/multi | 1,991 | **1.4×** (2,787) |  |  |  |  |  |  |  |  |  |  | **0.9×** (1,868) |  |  |  |  |  |  |  |  |  |  |  |
| C5 | 57.7 | 5.2× (299) |  |  |  |  |  |  |  |  |  |  | 6.8× (394) |  |  |  |  |  |  |  |  |  |  |  |
| C6/common | 10.5 | 1.6× (16.4) | 10× (108) | **1.4×** (15.1) | 13× (135) | 22× (232) | **0.9×** (9.71) | **0.7×** (7.44) | **0.4×** (4.62) | 14× (152) | **1.3×** (13.6) | failed | **0.3×** (3.34) | 11× (116) | failed | failed | 16× (171) | 312× (3,286) | 72× (758) | 4.3× (45.6) | 6.5× (68.3) | - | - | 12× (127) |
| C6/fuse | 11.0 | 1.5× (17.1) | 29× (325) | 3.1× (34.6) | 13× (148) | 24× (262) | **0.9×** (10.1) | **0.8×** (9.02) | **0.4×** (4.91) | 20× (219) | 2.3× (25.7) | failed | **0.6×** (6.69) | wrong | failed | failed | 23× (256) | 439× (4,847) | 69× (758) | 6.4× (70.4) | 9.6× (105) | - | - | 13× (141) |
| C7 | 23.1 | **1.2×** (28.0) | 16× (370) | 15× (353) | 8.9× (205) | 12× (268) | **0.7×** (16.6) | 2.1× (48.7) | 8.7× (202) | 10× (237) | **0.9×** (21.2) | failed | **0.7×** (17.3) | 39× (903) | failed | 3.0× (70.2) | 8.3× (191) | 190× (4,391) | 25× (586) | 2.6× (59.6) | 3.9× (89.3) | - | - | 6.1× (141) |
| C8/sphere-box | 8.23 | **0.8×** (6.30) | 187× (1,541) | 2.3× (18.8) | 2.4× (20.1) | 39× (324) | **0.4×** (3.66) | **0.8×** (6.28) | **0.4×** (3.34) | 5.2× (43.1) | 3.5× (28.5) | failed | **0.5×** (4.41) | wrong | failed | failed | 157× (1,290) | 5,871× (48,348) | 340× (2,802) | 42× (346) | 63× (519) | - | - | 20× (163) |
| C8/sphere+sphere | 5.20 | 2.0× (10.2) | 549× (2,859) | 2.8× (14.8) | 1.9× (10.1) | 38× (199) | 1.6× (8.16) | **1.1×** (5.85) | **0.5×** (2.51) | over 20 s | **1.2×** (6.38) | failed | **0.6×** (3.30) | 2.8× (14.5) | failed | failed | 416× (2,162) | over 30 s | 978× (5,089) | wrong | 197× (1,026) | - | - | 28× (146) |
| C8/cone-cylinder | 12.2 | 2.6× (32.1) | 19× (235) | 19× (236) | 14× (169) | 19× (238) | **1.0×** (12.3) | 4.6× (56.8) | 8.4× (102) | 16× (199) | 5.6× (69.0) | failed | **1.2×** (14.6) | 72× (878) | failed | 6.4× (78.8) | 10× (128) | 310× (3,795) | 44× (540) | 3.4× (41.3) | 5.1× (61.9) | - | - | 13× (155) |
| C8/torus-box | 6.75 | **0.4×** (2.58) | 780× (5,265) | 1.7× (11.6) | 2.0× (13.4) | 25× (165) | **0.5×** (3.54) | **0.5×** (3.06) | **0.4×** (2.52) | over 20 s | 2.0× (13.4) | wrong | **0.3×** (2.18) | wrong | failed | failed | 312× (2,107) | 12,515× (84,437) | 757× (5,108) | 89× (602) | 134× (903) | - | - | 35× (233) |
| C8/torus*cylinder | 35.4 | **1.0×** (36.7) | 9.4× (332) | 7.1× (250) | 6.3× (224) | 17× (612) | **0.6×** (22.1) | 1.8× (65.0) | 4.7× (167) | 6.0× (214) | 2.3× (80.3) | wrong | **0.4×** (12.7) | wrong | failed | failed | 5.3× (186) | 179× (6,347) | 173× (6,133) | 1.6× (56.0) | 2.4× (83.8) | - | - | 6.1× (216) |
| C9/L1/seq | 45.9 | **1.2×** (55.8) | **0.5×** (21.1) | 4.5× (209) | 2.0× (93.1) | 15× (695) | **1.0×** (46.9) | **1.0×** (46.5) | **0.6×** (28.0) | 6.0× (275) | 2.8× (127) | 2.8× (129) | 1.6× (73.2) | 3.1× (143) | failed | failed | over 45 s | 7.5× (344) | **0.7×** (34.2) | failed | **0.2×** (7.84) | - | - | 8.4× (386) |
| C9/L1/multi | 45.9 | **1.2×** (54.8) | **0.5×** (21.1) | 4.5× (209) | 2.0× (92.9) | 15× (680) | **0.9×** (39.0) | **0.8×** (35.9) | - | 5.3× (241) | 4.6× (212) | 2.8× (129) | **1.1×** (50.8) | - | - | - | - | 7.4× (339) | **1.2×** (55.0) | **0.1×** (4.18) | - | - | - | - |
| C9/L2/seq | 682 | **1.3×** (864) | **0.4×** (268) | 4.6× (3,116) | 2.1× (1,435) | 15× (10,117) | **1.4×** (940) | **0.8×** (522) | **0.4×** (280) | 5.2× (3,580) | 23× (15,398) | failed | 8.6× (5,902) | 7.1× (4,866) | failed | failed | over 45 s | 6.8× (4,613) | **0.4×** (241) | failed | **0.3×** (184) | - | - | 6.8× (4,628) |
| C9/L2/multi | 674 | **1.3×** (843) | **0.4×** (274) | 4.0× (2,685) | 2.1× (1,405) | 15× (10,012) | **0.9×** (632) | **0.7×** (482) | - | wrong | 4.8× (3,252) | failed | **1.1×** (770) | - | - | - | - | 6.8× (4,577) | **1.3×** (863) | **0.1×** (64.5) | - | - | - | - |
| C9/L3/seq | 11,836 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C9/L3/multi | 11,617 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C10/tangent-hole | 10.1 | **0.9×** (8.99) | 11× (113) | 7.5× (75.4) | 4.4× (43.8) | 19× (195) | failed | **1.2×** (12.4) | - | 8.6× (86.9) | failed | failed | **1.0×** (10.2) | wrong | failed | failed | failed | 192× (1,933) | 38× (382) | 2.5× (25.2) | 3.7× (37.7) | - | - | 14× (139) |
| C10/tangent-boss | 8.63 | **0.5×** (4.27) | 13× (112) | 3.1× (26.9) | 3.3× (28.6) | 20× (172) | **0.2×** (1.83) | **1.3×** (11.6) | **0.8×** (7.24) | 10× (88.0) | 2.8× (24.3) | failed | **0.8×** (6.72) | wrong | failed | failed | 4.5× (38.5) | 132× (1,142) | 15× (129) | wrong | 2.2× (19.1) | - | - | 16× (135) |
| C10/cyl+cyl-tangent | 10.4 | **0.4×** (3.67) | 21× (217) | 3.8× (39.5) | 1.9× (19.6) | 28× (288) | **0.0×** (0.25) | **0.7×** (6.92) | **0.4×** (4.03) | 5.5× (57.4) | **0.8×** (8.09) | failed | **0.8×** (7.80) | 16× (163) | failed | failed | 8.0× (83.2) | 176× (1,824) | 16× (162) | 2.4× (24.8) | 3.6× (37.1) | - | - | 14× (141) |
| C10/cyl-cyl-inner-tangent | 8.83 | **0.3×** (3.03) | 24× (216) | 4.5× (39.9) | 2.9× (25.6) | 13× (118) | failed | **0.5×** (4.11) | - | 4.0× (35.3) | failed | failed | wrong | wrong | failed | failed | failed | 292× (2,578) | 67× (592) | 5.6× (49.1) | 8.3× (73.5) | - | - | failed |
| C10/coincident-wall | 3.64 | **1.3×** (4.59) | 31× (114) | 7.9× (28.7) | 7.5× (27.4) | 50× (182) | **1.0×** (3.54) | 3.9× (14.1) | 2.0× (7.31) | 17× (61.2) | 4.3× (15.8) | 11× (40.9) | 2.1× (7.54) | 44× (158) | failed | failed | 47× (171) | 403× (1,465) | 156× (568) | 321× (1,168) | 21× (76.2) | - | - | 57× (207) |
| C10/same-hole-again | 0.54 | 0.18 | 210× (113) | 27× (14.4) | 44× (23.6) | 296× (160) | 0.29 | 16× (8.76) | 9.2× (4.96) | 118× (63.8) | 26× (13.8) | 59× (31.9) | 12× (6.50) | 144× (77.5) | failed | failed | 231× (124) | 2,571× (1,386) | 709× (382) | over 20 s | 104× (56.0) | - | - | failed |
| C11/fillet-box12 | no function | 55.2 | - | 109 | 94.5 | 544 | 41.0 | 30.5 | wrong | 489 | 40.3 | - | 56.1 | 15.2 | - | - | - | - | - | - | - | - | - | - |
| C11/bracket-fillet1 | no function | 15.3 | - | 67.2 | 60.8 | 659 | 10.2 | 32.7 | 18.4 | 202 | 42.9 | - | 40.8 | - | - | - | - | - | - | - | - | - | - | - |
| C11/bracket-fillet2 | no function | 35.0 | - | 121 | 59.9 | 574 | 27.0 | failed | failed | 329 | wrong | - | 69.1 | - | - | - | - | - | - | - | - | - | - | - |
| C11/chamfer-box12 | no function | 44.1 | - | 178 | wrong | 260 | 38.6 | - | 17.6 | 351 | 46.3 | - | failed | 15.5 | - | - | - | - | - | - | - | - | - | - |
| C12 | no function | 15.8 | - | 31.6 | 44.0 | 132 | 9.61 | 58.9 | 8.98 | 137 | 22.9 | - | 8.17 | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab-box | 14.4 | 2.1× (30.2) | - | - | - | - | - | - | - | - | - | - | 32× (468) | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab-slab | 32.1 | **1.5×** (47.5) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab+slab | 49.8 | **1.0×** (48.2) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab*slab | 29.9 | 1.6× (46.9) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C14/gap/1e-9 | 6.75 | **0.2×** (1.29) | **1.1×** (7.20) | 4.5× (30.1) | 6.0× (40.5) | 29× (194) | **0.9×** (5.96) | 2.2× (15.2) | **1.3×** (8.98) | 13× (86.3) | 4.0× (27.2) | 7.2× (48.6) | 1.8× (12.3) | 2.7× (18.3) | **1.2×** (8.07) | 2.4× (16.3) | **0.5×** (3.06) | 19× (125) | **1.4×** (9.59) | **0.1×** (0.73) | **0.2×** (1.03) | - | - | 20× (138) |
| C14/overlap/1e-9 | 6.75 | **0.2×** (1.29) | **1.1×** (7.20) | 4.5× (30.2) | 5.8× (39.4) | 29× (194) | **0.9×** (5.97) | 2.2× (15.1) | **1.3×** (8.98) | 13× (86.3) | 4.0× (27.2) | 7.2× (48.6) | 1.8× (12.3) | 2.7× (18.3) | failed | 3.1× (20.6) | **0.6×** (4.12) | 25× (166) | 2.1× (14.2) | **0.2×** (1.06) | **0.2×** (1.55) | - | - | 20× (138) |
| C14/step/1e-9 | 6.63 | 1.8× (11.9) | **0.6×** (3.81) | 2.7× (17.9) | 4.9× (32.6) | 28× (185) | 1.9× (12.5) | 2.4× (16.2) | **1.3×** (8.96) | 6.6× (43.5) | 4.1× (27.4) | 6.8× (45.0) | 1.9× (12.5) | 1.5× (10.2) | failed | over 45 s | **0.6×** (4.21) | 30× (200) | 2.7× (17.6) | **0.2×** (1.21) | **0.3×** (1.79) | - | - | 23× (155) |
| C14/gap/1e-7 | 6.75 | **0.2×** (1.29) | **1.1×** (7.20) | 8.1× (54.5) | 5.8× (39.4) | 29× (194) | failed | 2.2× (15.1) | **1.3×** (8.98) | 13× (86.3) | 4.0× (27.2) | 7.1× (47.8) | 1.8× (12.3) | 2.7× (18.3) | **1.2×** (8.07) | 2.4× (16.3) | **0.5×** (3.06) | 18× (123) | **1.4×** (9.59) | **0.1×** (0.73) | **0.2×** (1.03) | - | - | 21× (141) |
| C14/overlap/1e-7 | 6.75 | **0.2×** (1.29) | **1.1×** (7.20) | 8.1× (54.5) | 5.8× (39.4) | 29× (194) | **0.9×** (5.96) | 2.2× (15.2) | **1.3×** (8.98) | 13× (86.3) | 4.0× (27.2) | 7.2× (48.6) | 1.8× (12.3) | 2.7× (18.3) | failed | 3.1× (20.6) | **0.6×** (4.12) | 26× (176) | 2.1× (14.2) | **0.2×** (1.06) | **0.2×** (1.55) | - | - | 20× (138) |
| C14/step/1e-7 | 9.15 | **1.3×** (11.9) | **0.4×** (3.81) | 2.6× (23.9) | 3.6× (33.4) | 21× (190) | failed | 1.8× (16.1) | **1.0×** (8.96) | 5.8× (53.5) | failed | 6.0× (54.8) | **1.4×** (12.5) | **1.1×** (10.2) | failed | over 45 s | **0.6×** (5.33) | 24× (215) | 2.1× (19.6) | **0.1×** (1.35) | **0.2×** (2.00) | - | - | 17× (155) |
| C14/gap/1e-5 | 6.23 | **0.0×** (0.22) | **1.0×** (6.45) | 4.1× (25.8) | 6.2× (38.6) | 33× (206) | **0.4×** (2.40) | 2.4× (15.0) | failed | 19× (121) | 4.4× (27.2) | 7.7× (47.8) | 2.0× (12.3) | 1.7× (10.4) | **1.3×** (8.07) | 2.6× (16.3) | **0.5×** (3.07) | 20× (125) | 1.5× (9.59) | **0.1×** (0.73) | **0.2×** (1.03) | - | - | 19× (121) |
| C14/overlap/1e-5 | 10.4 | **0.8×** (7.91) | **0.7×** (7.20) | 3.8× (39.3) | 5.9× (61.2) | 19× (194) | **0.6×** (6.50) | **1.5×** (15.2) | **0.9×** (8.98) | 8.3× (86.3) | 2.6× (27.2) | 4.0× (41.3) | **1.2×** (12.3) | 1.8× (18.4) | **1.2×** (12.6) | 2.0× (20.7) | **0.4×** (4.12) | 17× (175) | **1.4×** (14.2) | **0.1×** (1.06) | **0.1×** (1.55) | - | - | 13× (138) |
| C14/step/1e-5 | 9.15 | **1.5×** (13.5) | **0.6×** (5.50) | 3.5× (31.9) | 4.3× (39.8) | 21× (190) | **1.3×** (11.6) | 1.9× (17.1) | failed | 5.7× (52.2) | 18× (168) | 6.2× (56.8) | 5.9× (54.2) | **1.3×** (11.6) | failed | over 45 s | **0.6×** (5.33) | 24× (216) | 2.1× (19.6) | **0.1×** (1.35) | **0.2×** (2.00) | - | - | failed |
| C14/gap/1e-3 | 6.23 | **0.0×** (0.22) | **1.0×** (6.45) | 4.1× (25.8) | 6.2× (38.6) | 33× (208) | **0.4×** (2.40) | 2.4× (15.0) | **1.4×** (8.96) | 19× (121) | 4.4× (27.2) | 7.7× (47.8) | 2.0× (12.3) | 1.7× (10.4) | **1.3×** (8.07) | 2.6× (16.3) | **0.5×** (3.06) | 20× (124) | 1.5× (9.59) | **0.1×** (0.73) | **0.2×** (1.03) | - | - | 19× (118) |
| C14/overlap/1e-3 | 10.4 | **0.8×** (7.91) | **0.7×** (7.20) | 3.8× (39.3) | 5.9× (61.2) | 18× (192) | **0.6×** (6.50) | **1.5×** (15.2) | **0.9×** (8.98) | 8.2× (85.7) | 2.6× (27.2) | 4.0× (41.3) | **1.2×** (12.3) | 1.8× (18.4) | **1.3×** (13.5) | 2.0× (20.7) | **0.4×** (4.12) | 17× (176) | **1.4×** (14.2) | **0.1×** (1.06) | **0.1×** (1.55) | - | - | 13× (138) |
| C14/step/1e-3 | 9.15 | **1.5×** (13.5) | **0.6×** (5.50) | 3.5× (31.9) | 4.4× (40.2) | 28× (255) | **1.3×** (11.6) | 1.9× (17.3) | **1.0×** (9.39) | 6.7× (61.2) | 3.0× (27.5) | 6.2× (56.9) | **1.4×** (12.5) | 1.8× (16.8) | failed | failed | **0.6×** (5.72) | 24× (223) | 2.2× (19.7) | **0.2×** (1.45) | **0.2×** (2.15) | - | - | 16× (150) |
| C15/plate32 | 3,884 | **0.0×** (0.000) |  |  |  |  |  |  |  |  |  |  | **1.0×** (3,883) |  |  |  |  |  |  |  |  |  |  |  |
| C15/ball | 202 | **0.0×** (0.008) | - | 1.6× (321) | **1.0×** (202) | 2.8× (562) | **1.0×** (208) | 1.6× (321) | **0.7×** (152) | wrong | 3.9× (783) | failed | 4.1× (822) | - | failed | failed | - | - | - | - | - | - | - | - |
| C15/ring | 292 | **0.0×** (0.008) | - | **1.1×** (315) | **1.2×** (342) | 2.2× (652) | **0.8×** (231) | **1.1×** (329) | **1.1×** (318) | wrong | 2.7× (792) | - | 3.0× (890) | - | failed | failed | - | - | - | - | - | - | - | - |
| C15/slab | 221 | **0.0×** (0.008) | - | - | - | - | - | - | - | - | - | - | 4.3× (957) | - | - | - | - | - | - | - | - | - | - | - |
| C15/rounded-block | no function | 0.008 | - | 84.5 | 90.8 | 1,132 | 81.1 | 99.6 | 592 | wrong | 212 | - | 209 | - | - | - | - | - | - | - | - | - | - | - |
| C15/bracket | no function | 0.008 | - | 44.7 | 74.9 | 413 | 39.7 | failed | failed | wrong | 186 | - | 117 | - | - | - | - | - | - | - | - | - | - | - |
| C16/mass/plate32 | 0.20 | 0.000 |  |  |  |  |  |  |  |  |  |  | 0.000 |  |  |  |  |  |  |  |  |  |  |  |
| C16/mass/bracket | no function | 0.008 | - | 0.42 | 0.63 | 2.17 | 0.10 | failed | failed | 0.11 | wrong | - | 0.091 | - | - | - | - | - | - | - | - | - | - | - |
| C16/points/plate10 | 0.20 | over 55 s |  |  |  |  |  |  |  |  |  |  | 0.000 |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/plate10 | 0.31 | over 55 s |  |  |  |  |  |  |  |  |  |  | 0.000 |  |  |  |  |  |  |  |  |  |  |  |
| C16/points/ring | 0.20 | 0.000 |  |  |  |  |  |  |  |  |  |  | 0.000 |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/ring | 0.24 | 0.000 |  |  |  |  |  |  |  |  |  |  | 0.000 |  |  |  |  |  |  |  |  |  |  |  |
| C16/points/bracket | no function | 37.0 |  |  |  |  |  |  |  |  |  |  | 0.000 |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/bracket | no function | 0.000 |  |  |  |  |  |  |  |  |  |  | 0.000 |  |  |  |  |  |  |  |  |  |  |  |
| C17/export | 0.20 | 0.000 |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C17/import | 3,679 | **0.8×** (2,868) |  |  |  |  |  |  |  |  |  |  | **0.4×** (1,331) |  |  |  |  |  |  |  |  |  |  |  |
| C19/boxes | 0.20 | 0.008 | 0.008 | 0.42 | - | - | 0.091 | - | - | - | - | - | 0.091 | - | - | - | - | - | - | - | - | - | - | - |
| C19/boxes/again | 0.20 | 0.008 | 0.008 | 0.42 | - | - | 0.091 | - | - | - | - | - | 0.091 | - | - | - | - | - | - | - | - | - | - | - |
| C19/rods | 0.20 | 0.008 | 0.000 | 0.42 | - | - | 0.097 | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/rods/again | 0.20 | 0.008 | 0.000 | 0.42 | - | - | 0.089 | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/rings | 0.20 | 0.008 | over 40 s | 0.42 | - | - | 0.11 | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/rings/again | 0.20 | 0.008 | over 40 s | 0.42 | - | - | 0.13 | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/cone-ring | 0.20 | 0.008 | 0.000 | 0.38 | - | - | 0.11 | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/cone-ring/again | 0.20 | 0.008 | 0.000 | 0.35 | - | - | 0.11 | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ball | 0.20 | 0.008 | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ball/again | 0.20 | 0.008 | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ring | 0.20 | 0.008 | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ring/again | 0.20 | 0.008 | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-slab | 0.20 | 0.000 | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-slab/again | 0.20 | 0.000 | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/plate10-pin | 0.34 | 0.000 | 0.000 | 0.49 | - | - | over 20 s | - | - | - | - | over 45 s | wrong | - | - | - | - | over 45 s | - | - | - | - | - | - |
| C19/plate10-pin/again | 0.34 | 0.008 | 0.000 | 0.42 | - | - | over 20 s | - | - | - | - | over 45 s | wrong | - | - | - | - | over 45 s | - | - | - | - | - | - |
| C19/plate10-plate10 | 0.35 | 0.000 |  |  |  |  |  |  |  |  |  | over 45 s | 0.000 |  |  |  |  |  |  |  |  |  |  |  |
| C19/plate10-plate10/again | 0.35 | 0.000 | over 40 s | over 20 s | - | - | over 45 s | - | - | - | - | over 45 s | 0.082 | - | - | - | - | over 45 s | - | - | - | - | - | - |
| C19/random | 0.44 | wrong |  |  |  |  |  |  |  |  |  | - | wrong |  |  |  |  |  |  |  |  |  |  |  |
| C20/assembly1000 | 13.7 | **0.0×** (0.000) |  |  |  |  |  |  |  |  |  |  | - |  |  |  |  |  |  |  |  |  |  |  |
| C21/block-hole | 0.20 | 13× (2.62) | - | 0.59 | 0.63 | - | 5.4× (1.10) | - | - | - | - | - | wrong | - | failed | - | - | - | - | - | - | - | - | - |
| C21/torus | 0.20 | 427× (86.7) | - | 0.36 | 0.63 | - | 266× (53.9) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C21/plate32 | 0.20 | 2,714× (551) |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C21/plate32-across | 0.20 | 224× (45.4) |  |  |  |  |  |  |  |  |  |  | wrong |  |  |  |  |  |  |  |  |  |  |  |
| C21/menger2 | 0.52 | 84× (43.3) | - | 28× (14.2) | 42× (21.5) | - | 102× (52.7) | - | - | - | - | failed | 52× (26.8) | - | - | - | - | - | - | - | - | - | - | - |
| C21/slab | 0.20 | 480× (97.4) | - | - | - | - | - | - | - | - | - | - | 676× (137) | - | - | - | - | - | - | - | - | - | - | - |
| C22/block-hole | 22.8 | **0.7×** (14.9) | 10.0× (227) | 2.8× (63.9) | 3.3× (74.7) | 7.1× (161) | **0.5×** (12.4) | - | - | - | - | - | **1.1×** (25.2) | - | failed | - | - | - | - | - | - | - | - | - |
| C22/torus | 36.3 | **1.0×** (37.6) | 201× (7,273) | 17× (628) | 9.8× (357) | 10.0× (362) | 3.4× (124) | - | - | - | - | - | 2.2× (79.2) | - | - | - | - | - | - | - | - | - | - | - |
| C22/plate32 | 2,743 | **1.0×** (2,633) |  |  |  |  |  |  |  |  |  |  | 1.8× (4,982) |  |  |  |  |  |  |  |  |  |  |  |
| C22/plate32-across | 544 | **0.9×** (490) |  |  |  |  |  |  |  |  |  |  | **0.7×** (405) |  |  |  |  |  |  |  |  |  |  |  |
| C22/menger2 | 489 | **0.6×** (276) | **0.8×** (369) | 5.1× (2,506) | 3.3× (1,615) | 15× (7,539) | **1.0×** (475) | - | - | - | - | failed | **1.0×** (475) | - | - | - | - | - | - | - | - | - | - | - |
| C22/slab | 46.5 | **1.0×** (44.8) | - | - | - | - | - | - | - | - | - | - | 5.8× (268) | - | - | - | - | - | - | - | - | - | - | - |
| C23/H50/build | 147 | **1.0×** (145) | 28× (4,179) | 7.6× (1,124) | 4.5× (666) | over 45 s | over 20 s | **1.4×** (212) | over 20 s | 7.4× (1,086) | 55× (8,031) | failed | 25× (3,747) | over 45 s | failed | failed | - | over 45 s | over 45 s | failed | over 45 s | - | - | 26× (3,822) |
| C23/H50/change | 137 | **1.0×** (134) | 30× (4,179) | 7.9× (1,082) | 4.8× (663) | over 45 s | over 20 s | 1.5× (212) | over 20 s | 7.9× (1,086) | 60× (8,236) | failed | 27× (3,743) | over 45 s | failed | failed | - | over 45 s | failed | failed | over 45 s | - | - | 28× (3,856) |
| C23/H100/build | 292 | **1.0×** (294) | 28× (8,256) | 8.0× (2,326) | 3.5× (1,021) | over 45 s | over 45 s | **1.2×** (360) | over 20 s | 7.5× (2,189) | 85× (24,891) | failed | 47× (13,875) | over 45 s | failed | failed | - | over 45 s | over 45 s | failed | over 45 s | - | - | over 20 s |
| C23/H100/change | 283 | **1.0×** (283) | 29× (8,249) | 8.1× (2,283) | 3.6× (1,017) | over 45 s | over 45 s | **1.3×** (360) | over 20 s | over 20 s | 89× (25,156) | failed | 53× (14,921) | over 45 s | failed | failed | - | over 45 s | failed | failed | over 45 s | - | - | over 20 s |
| C23/H200/build | 581 | **1.1×** (661) |  |  |  | over 45 s |  |  |  |  |  | failed | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C23/H200/change | 572 | over 55 s |  |  |  | over 45 s |  |  |  |  |  | failed | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C24/place | 131 | **0.8×** (108) |  |  |  |  |  |  |  |  |  |  | 146× (19,225) |  |  |  |  |  |  |  |  |  |  |  |
| C24/mass | 0.20 | 0.008 |  |  |  |  |  |  |  |  |  |  | 0.000 |  |  |  |  |  |  |  |  |  |  |  |
| C25/field-box | 15.4 | 2.6× (40.7) | - | 14× (219) | 3.1× (47.7) | - | - | - | - | - | - | - | 26× (401) | - | - | - | - | - | - | - | - | - | - | - |
| C25/field-field | 38.4 | **1.5×** (55.8) | - | 12× (451) | 3.8× (145) | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C25/field+field | 53.9 | **1.0×** (55.0) | - | 8.5× (456) | 2.7× (147) | - | - | - | - | - | - | - | 62× (3,313) | - | - | - | - | - | - | - | - | - | - | - |
| C26/grid3 | 13.7 | 5.7× (77.7) | 1.8× (24.5) | 2.2× (30.2) | 3.1× (43.0) | 117× (1,603) | 21× (293) | 3.8× (51.9) | - | 5.5× (74.6) | - | - | 3.5× (47.3) | - | - | - | - | 5.7× (77.5) | 3.1× (42.1) | **0.2×** (2.58) | - | - | - | - |
| C26/grid7x4x4 | 10.9 | 19× (208) | 6.9× (75.7) | 2.9× (31.7) | 7.3× (79.5) | 569× (6,203) | over 45 s | 15× (169) | - | 6.8× (74.6) | - | - | 18× (195) | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C26/grid6 | 11.2 | 28× (312) | 11× (122) | 3.5× (39.1) | 9.4× (105) | 1,101× (12,340) | over 45 s | 22× (248) | - | 6.7× (74.6) | - | - | 7.4× (83.4) | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C26/grid10 | 13.9 | 68× (942) |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C26/wall6 | 36.3 | 4.9× (177) | 2.0× (73.2) | 3.6× (129) | 3.9× (140) | 53× (1,909) | 6.9× (252) | 3.1× (113) | - | 15× (561) | - | - | 3.5× (126) | - | - | - | - | 7.2× (261) | - | - | - | - | - | - |
| C26/wall20 | 108 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C27/read/bracket-5 | 25.4 | **0.9×** (23.1) | - | 2.7× (68.2) | 8.3× (211) | 6.5× (165) | **0.8×** (21.6) | **0.4×** (10.9) | - | - | failed | failed | **0.5×** (13.1) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/bracket-5 | 4.82 | **0.9×** (4.38) | - | 21× (101) | 47× (228) | 45× (216) | **0.4×** (1.91) | 3.5× (16.7) | - | - | failed | failed | 2.6× (12.5) | over 45 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/bracket-6 | 25.4 | **0.9×** (23.1) | - | 2.7× (67.9) | 7.5× (190) | over 45 s | **0.8×** (21.4) | **0.4×** (10.9) | - | - | failed | failed | **0.5×** (13.1) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/bracket-6 | 4.82 | **0.9×** (4.38) | - | 21× (101) | 43× (207) | over 45 s | **0.4×** (1.87) | 3.5× (16.7) | - | - | failed | failed | 2.6× (12.5) | over 45 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/wavy-5 | 108 | **0.7×** (78.5) | - | **1.3×** (140) | 7.0× (754) | 3.2× (350) | over 20 s | **0.8×** (82.6) | - | - | failed | failed | **0.6×** (60.1) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/wavy-5 | 12.2 | **1.1×** (13.6) | - | 16× (189) | 50× (605) | 71× (862) | over 20 s | 3.4× (41.3) | - | - | failed | failed | 109× (1,323) | over 45 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/wavy-6 | 108 | **0.7×** (78.5) | - | **1.3×** (139) | 9.4× (1,011) | 3.3× (354) | over 20 s | **0.8×** (81.8) | - | - | failed | failed | **0.6×** (60.1) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/wavy-6 | 12.2 | **1.1×** (13.6) | - | 15× (187) | 71× (861) | 70× (853) | over 20 s | 3.3× (39.9) | - | - | failed | failed | 109× (1,322) | over 45 s | - | - | - | - | - | - | - | - | - | - |
| C28/crossing | 1.86 | 3.9× (7.33) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C28/roof | 1.81 | 6.1× (11.0) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |

## Memory of a result once the solids that it came from are gone

The first column is Heartwood in kB. The others are factors, with kB in brackets.

| Case | Heartwood | OpenCASCADE 8.0.1 | Manifold 4.0.0 | springrep 2.6.1 | next.BREP 0.40.0 | SolidCraft 0.69.1 (solidcore) | arris 0.15.0 | cad-kernel 0.42.1 | anvil-brep 0.2.0 | SMLib (smlib-rs) | remus 2026.2.2 | keel 0.1 (f8b68bb) | brepkit 4.12.12 | vcad-kernel 0.10.0 | truck (32d7780) | monstertruck 0.4.3 | CGAL 6.2.1 corefinement | CGAL 6.2.1 Nef polyhedra | geogram 1.10.2 | Cherchi et al. (7bd6c26) | libigl 2.6.3 | SISL 4.7 (3eab298) | GoTools 5.0 (084589a) | SolveSpace (1afc496) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| C1 | 11.5 | **1.3×** (14.9) | 9.8× (113) | 2.7× (31.0) | 2.6× (30.1) | 12× (138) | 2.2× (25.4) | **0.8×** (8.87) | **0.4×** (4.96) | 5.5× (63.3) | 2.9× (33.8) | 2.9× (33.9) | 1.6× (18.5) | 8.5× (97.8) | failed | 4.7× (53.9) | 7.2× (83.2) | 187× (2,159) | 33× (383) | 2.2× (25.3) | 3.3× (37.8) | - | - | 12× (134) |
| C2 | 24.0 | **1.2×** (28.6) | **0.4×** (8.84) | 2.4× (57.5) | 1.8× (42.3) | 11× (266) | 1.7× (40.8) | **0.7×** (17.2) | **0.4×** (9.44) | 4.3× (103) | 3.0× (71.5) | 2.4× (56.5) | **1.2×** (28.3) | **0.8×** (18.4) | **0.5×** (13.0) | **1.1×** (25.9) | **0.2×** (4.12) | 7.3× (174) | **0.5×** (12.4) | **0.0×** (0.97) | **0.1×** (1.32) | - | - | 5.7× (136) |
| C3 | 15.4 | 1.6× (25.1) | **0.5×** (7.14) | 2.9× (45.0) | 2.5× (38.3) | 12× (180) | 2.5× (38.6) | **1.0×** (15.5) | **0.6×** (8.99) | 7.7× (118) | 2.4× (36.4) | 3.2× (49.3) | **1.0×** (15.1) | **1.1×** (16.8) | failed | failed | **0.3×** (3.87) | 9.5× (147) | **0.8×** (12.2) | wrong | **0.1×** (1.19) | - | - | 8.6× (133) |
| C4/N4/seq | 40.0 | **1.5×** (59.9) | 44× (1,752) | 9.3× (374) | 3.4× (136) |  | over 20 s | **0.9×** (34.1) | **0.5×** (19.2) | 7.1× (283) | 14× (543) |  | 7.3× (293) | 19× (764) | failed | over 45 s |  |  | over 45 s | over 45 s | over 45 s | - | - | 32× (1,293) |
| C4/N4/multi | 40.1 | **1.5×** (59.9) | 44× (1,755) | 4.0× (160) | 3.6× (144) | 19× (761) | 3.4× (137) | **0.9×** (35.4) | - | 7.9× (315) | 4.0× (159) | 3.6× (143) | 1.6× (62.5) | - | - | - | - |  |  |  | - | - | - | - |
| C4/N10/seq | 203 |  | 54× (10,948) |  | 3.6× (726) | over 45 s | over 45 s | **0.9×** (192) |  |  | 102× (20,684) | over 45 s |  | over 45 s | failed | failed | over 45 s | over 45 s | over 45 s | over 45 s | over 45 s | - | - | over 45 s |
| C4/N10/multi | 204 | 1.5× (312) | 54× (10,948) | 4.7× (955) | 4.0× (817) |  |  |  | - |  | 4.9× (991) | over 45 s | 1.9× (394) | - | - | - | - | over 45 s | - | - | - | - | - | - |
| C4/N32/seq | 2,001 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C4/N32/multi | 1,997 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C5 | 1,998 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C6/common | 10.5 | 1.6× (17.0) | 10× (108) | **1.4×** (15.1) | 13× (134) | 22× (231) | 1.8× (19.1) | **0.7×** (7.08) | **0.4×** (4.62) | 14× (152) | **1.4×** (14.6) | failed | **0.9×** (9.39) | 11× (116) | failed | failed | 16× (171) | 342× (3,591) | 72× (758) |  | 6.5× (68.3) | - | - | 12× (127) |
| C6/fuse | 15.7 | **1.4×** (22.5) | 21× (325) | 2.8× (44.2) | 9.4× (148) | 17× (260) | **1.1×** (17.5) | **0.6×** (8.68) | **0.3×** (4.91) | 14× (219) | 2.0× (32.0) | failed | **0.7×** (11.4) | wrong | failed | failed | 16× (256) | 394× (6,179) | 48× (758) |  |  | - | - | 9.0× (141) |
| C7 | 27.8 | **1.2×** (33.4) | 13× (370) | 13× (373) | 7.4× (205) | 9.8× (272) | **0.8×** (23.6) | 1.7× (48.4) | 7.3× (202) | 8.5× (237) | **0.9×** (23.7) | failed | **0.7×** (18.9) | 33× (903) | failed | 2.5× (70.2) | 6.9× (191) | 202× (5,622) | 21× (586) | 2.1× (59.6) | 3.2× (88.0) | - | - | 5.1× (141) |
| C8/sphere-box | 8.31 | **1.0×** (8.31) | 186× (1,541) | 2.3× (18.8) | 2.4× (20.1) | 42× (350) | 2.9× (24.2) | **0.8×** (6.29) | **0.4×** (3.34) | 5.2× (43.1) | 8.4× (70.0) | failed | **1.1×** (9.33) | wrong | failed | failed | 155× (1,290) |  | 337× (2,802) | 42× (346) |  | - | - | 20× (163) |
| C8/sphere+sphere | 5.32 | 2.5× (13.5) | 538× (2,859) | 2.8× (14.8) | 1.9× (10.1) | 34× (178) | 1.8× (9.47) | **1.1×** (5.88) | **0.5×** (2.51) | over 20 s | 9.7× (51.7) | failed | **1.1×** (5.78) | 2.7× (14.5) | failed | failed | 407× (2,162) |  |  | wrong |  | - | - | 28× (146) |
| C8/cone-cylinder | 14.4 | 2.4× (35.1) | 16× (235) | 26× (379) | 12× (169) | 16× (235) | **1.4×** (19.5) | 3.9× (56.5) | 7.1× (102) | 14× (199) | 5.8× (83.6) | failed | **1.4×** (20.5) | 61× (878) | failed | 5.5× (78.8) | 8.8× (128) | 331× (4,778) | 37× (540) | 2.9× (41.3) | 4.1× (59.7) | - | - | 11× (155) |
| C8/torus-box | 6.86 | **0.6×** (4.08) | 767× (5,265) | 1.7× (11.6) | 2.0× (13.4) | 16× (113) | 3.5× (24.1) | **0.5×** (3.30) | **0.4×** (2.52) | over 20 s | 3.9× (26.6) | wrong | 1.5× (10.6) | wrong | failed | failed | 307× (2,107) |  |  | 88× (602) |  | - | - | 34× (233) |
| C8/torus*cylinder | 35.4 | **1.1×** (37.3) | 9.4× (332) | 11× (389) | 6.3× (224) | 20× (705) | **0.8×** (29.7) | 1.8× (64.6) | 4.7× (167) | 6.0× (214) | 2.3× (80.9) | wrong | **0.4×** (15.1) | wrong | failed | failed | 5.3× (186) |  |  | 1.6× (56.0) |  | - | - | 6.1× (216) |
| C9/L1/seq | 51.9 | **1.3×** (68.2) | **0.4×** (21.1) | 4.0× (208) | 1.8× (93.0) | 13× (694) | 2.2× (114) | **0.9×** (46.1) | **0.5×** (28.0) | 5.3× (275) | 5.5× (286) | 2.5× (129) | **1.3×** (67.7) | 2.8× (143) | failed | failed | over 45 s | 7.3× (377) | **0.7×** (34.2) | failed | **0.2×** (7.84) | - | - | 7.4× (386) |
| C9/L1/multi | 51.9 | **1.3×** (67.2) | **0.4×** (21.1) | 4.0× (208) | 1.8× (93.1) | 13× (679) | 2.1× (108) | **0.7×** (35.3) | - | 4.6× (241) | 4.3× (224) | 2.5× (129) | **1.1×** (58.8) | - | - | - | - | 7.3× (379) | **1.1×** (55.0) | **0.1×** (4.18) | - | - | - | - |
| C9/L2/seq | 688 | **1.3×** (902) | **0.4×** (268) | 4.5× (3,113) | 2.1× (1,418) |  | 2.1× (1,421) | **0.8×** (522) | **0.4×** (280) | 5.2× (3,580) | 24× (16,477) | failed | 8.4× (5,808) | 7.1× (4,866) | failed | failed | over 45 s | 7.0× (4,788) |  | failed |  | - | - | 6.7× (4,628) |
| C9/L2/multi | 680 | **1.3×** (882) | **0.4×** (274) | 3.9× (2,684) | 2.1× (1,418) |  | 1.6× (1,075) | **0.7×** (482) | - | wrong | 4.8× (3,250) | failed | **1.5×** (1,017) | - | - | - | - | 7.1× (4,805) | **1.3×** (863) | **0.1×** (64.5) | - | - | - | - |
| C9/L3/seq | 11,842 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C9/L3/multi | 11,623 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C10/tangent-hole | 13.3 | **1.4×** (18.6) | 8.5× (113) | 6.2× (83.0) | 3.3× (43.8) | 15× (194) | failed | **0.9×** (12.5) | - | 6.5× (87.0) | failed | failed | **1.3×** (16.6) | wrong | failed | failed | failed | 161× (2,148) | 29× (382) | 1.9× (25.2) | 2.8× (37.7) | - | - | 10× (139) |
| C10/tangent-boss | 13.7 | **1.2×** (16.8) | 8.2× (112) | 2.8× (38.3) | 2.1× (28.6) | 12× (170) | 1.7× (23.9) | **0.8×** (11.6) | **0.5×** (7.24) | 6.4× (88.0) | 2.3× (31.4) | failed | **1.4×** (18.7) | wrong | failed | failed | 2.8× (38.5) | 116× (1,592) | 9.4× (129) | wrong | **1.4×** (19.1) | - | - | 9.9× (135) |
| C10/cyl+cyl-tangent | 10.9 | **0.8×** (9.22) | 20× (217) | 4.8× (52.3) | 1.8× (19.6) | 26× (287) | **1.0×** (11.0) | **0.7×** (7.18) | **0.4×** (4.03) | 5.3× (57.4) | **1.0×** (10.8) | failed | **1.2×** (12.5) | 15× (163) | failed | failed | 7.7× (83.2) | 275× (2,985) |  | 2.3× (24.8) | 3.4× (37.1) | - | - | 13× (141) |
| C10/cyl-cyl-inner-tangent | 9.30 | **0.7×** (6.42) | 23× (216) | 4.6× (42.4) | 3.0× (27.5) | 13× (118) | failed | **0.5×** (4.36) | - | 3.8× (35.4) | failed | failed | wrong | wrong | failed | failed | failed | 361× (3,359) | 64× (592) |  | 7.9× (73.6) | - | - | failed |
| C10/coincident-wall | 12.0 | 1.6× (19.3) | 9.4× (113) | 3.4× (41.4) | 2.3× (27.3) | 15× (181) | 2.7× (32.4) | **1.2×** (14.2) | **0.6×** (7.31) | 5.1× (61.2) | 4.1× (49.7) | 3.4× (41.2) | 2.3× (28.0) | 13× (158) | failed | failed | 14× (171) | 182× (2,191) | 47× (568) |  | 6.3× (76.2) | - | - | 17× (207) |
| C10/same-hole-again | 13.6 | **1.2×** (15.6) | 8.3× (113) | 3.5× (47.9) | 1.7× (23.6) | 12× (159) | 2.4× (32.2) | **0.7×** (9.01) | **0.4×** (4.96) | 4.7× (63.8) | 3.5× (47.0) | 2.4× (32.3) | 1.5× (20.8) | 5.7× (77.4) | failed | failed | 9.1× (124) | 130× (1,761) | 28× (382) |  |  | - | - | failed |
| C11/fillet-box12 | no function | 55.9 | - | 109 | 94.5 | 543 | 56.2 | 30.5 | wrong | 489 | 60.3 | - | 63.8 | 15.2 | - | - | - | - | - | - | - | - | - | - |
| C11/bracket-fillet1 | no function | 21.5 | - | 71.2 | 60.8 | 647 | 24.8 | 32.3 | 18.4 | 202 | 64.7 | - | 67.9 | - | - | - | - | - | - | - | - | - | - | - |
| C11/bracket-fillet2 | no function | 42.9 | - | 130 | 59.8 | 572 | 48.1 | failed | failed | 329 | wrong | - | 122 | - | - | - | - | - | - | - | - | - | - | - |
| C11/chamfer-box12 | no function | 44.8 | - | 178 | wrong | 259 | 53.4 | - | 17.5 | 351 | 51.0 | - | failed | 15.6 | - | - | - | - | - | - | - | - | - | - |
| C12 | no function | 26.8 | - | 36.7 | 44.0 | 133 | 27.7 | 58.5 | 8.98 | 137 | 30.3 | - | 15.0 | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab-box | 95.7 | **0.5×** (50.8) | - | - | - | - | - | - | - | - | - | - | 5.1× (491) | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab-slab | 156 | **0.4×** (67.4) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab+slab | 232 | **0.3×** (79.6) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab*slab | 114 | **0.5×** (55.1) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C14/gap/1e-9 | 20.2 | **1.2×** (23.9) | **0.4×** (7.14) | 2.7× (54.1) | 2.0× (40.5) | 9.6× (193) | 2.0× (39.5) | **0.8×** (15.2) | **0.4×** (8.98) | 4.3× (86.3) | 1.8× (36.3) | 2.4× (48.6) | **0.7×** (15.0) | **0.9×** (18.3) | **0.4×** (8.08) | **0.8×** (16.3) | **0.2×** (3.06) | 9.4× (190) | **0.5×** (9.59) | **0.0×** (0.73) | **0.0×** (0.96) | - | - | 6.8× (138) |
| C14/overlap/1e-9 | 20.2 | **1.2×** (23.9) | **0.4×** (7.14) | 2.7× (54.1) | 2.0× (39.4) | 9.6× (193) | 2.0× (39.5) | **0.8×** (15.2) | **0.4×** (8.98) | 4.3× (86.3) | 1.8× (36.3) | 2.4× (48.6) | **0.7×** (15.0) | **0.9×** (18.3) | failed | **1.0×** (20.6) | **0.2×** (4.12) | 11× (225) | **0.7×** (14.2) | **0.1×** (1.06) | **0.1×** (1.12) | - | - | 6.8× (138) |
| C14/step/1e-9 | 10.1 | 2.8× (28.5) | **0.4×** (3.75) | 2.2× (22.6) | 3.2× (32.7) | 18× (184) | 4.7× (47.3) | 1.6× (16.3) | **0.9×** (8.96) | 4.3× (43.5) | 3.6× (36.5) | 4.5× (44.9) | 1.5× (15.1) | **1.0×** (10.2) | failed | over 45 s | **0.4×** (4.21) | 26× (264) | 1.8× (17.6) | **0.1×** (1.21) | **0.2×** (1.57) | - | - | 15× (155) |
| C14/gap/1e-7 | 20.2 | **1.2×** (23.9) | **0.4×** (7.14) | 3.4× (68.7) | 2.0× (39.4) | 9.6× (193) | failed | **0.8×** (15.2) | **0.4×** (8.98) | 4.3× (86.3) | 1.8× (36.3) | 2.4× (47.8) | **0.7×** (15.0) | **0.9×** (18.3) | **0.4×** (8.08) | **0.8×** (16.3) | **0.2×** (3.06) | 9.4× (189) | **0.5×** (9.59) | **0.0×** (0.73) | **0.0×** (0.96) | - | - | 7.0× (141) |
| C14/overlap/1e-7 | 20.2 | **1.2×** (23.9) | **0.4×** (7.14) | 3.4× (68.7) | 2.0× (39.4) | 9.6× (193) | 2.0× (39.5) | **0.8×** (15.2) | **0.4×** (8.98) | 4.3× (86.3) | 1.8× (36.3) | 2.4× (48.6) | **0.7×** (15.0) | **0.9×** (18.3) | failed | **1.0×** (20.6) | **0.2×** (4.12) | 12× (236) | **0.7×** (14.2) | **0.1×** (1.06) | **0.1×** (1.22) | - | - | 6.8× (138) |
| C14/step/1e-7 | 13.7 | 2.1× (28.5) | **0.3×** (3.75) | 1.9× (26.2) | 2.4× (33.4) | 14× (189) | failed | **1.2×** (16.3) | **0.7×** (8.96) | 3.9× (53.5) | failed | 4.0× (55.2) | **1.1×** (15.1) | **0.7×** (10.2) | failed | over 45 s | **0.4×** (5.33) | 20× (281) | **1.4×** (19.6) | **0.1×** (1.35) | **0.1×** (1.75) | - | - | 11× (155) |
| C14/gap/1e-5 | 20.8 | **1.1×** (23.6) | **0.3×** (6.39) | 2.8× (58.0) | 1.9× (38.6) | 9.8× (205) | 1.8× (36.9) | **0.7×** (15.1) | failed | 5.8× (121) | 1.7× (36.3) | 2.3× (47.8) | **0.7×** (15.0) | **0.5×** (10.4) | **0.4×** (8.08) | **0.8×** (16.3) | **0.1×** (3.06) | 9.2× (192) | **0.5×** (9.59) | **0.0×** (0.73) | **0.0×** (0.96) | - | - | 5.8× (121) |
| C14/overlap/1e-5 | 20.2 | **1.2×** (23.5) | **0.4×** (7.14) | 2.7× (53.5) | 3.0× (61.3) | 9.6× (193) | 2.0× (39.7) | **0.8×** (15.4) | **0.4×** (8.98) | 4.3× (86.3) | 1.8× (36.3) | 2.0× (41.3) | **0.7×** (15.0) | **0.9×** (18.4) | **0.6×** (12.6) | **1.0×** (20.7) | **0.2×** (4.12) | 12× (236) | **0.7×** (14.2) | **0.1×** (1.06) | **0.1×** (1.22) | - | - | 6.8× (138) |
| C14/step/1e-5 | 13.7 | 2.1× (29.3) | **0.4×** (5.44) | 2.8× (38.7) | 2.9× (39.8) | 14× (189) | 3.5× (47.9) | **1.3×** (17.2) | failed | 3.8× (52.2) | 13× (183) | 4.1× (56.8) | 5.2× (71.9) | **0.8×** (11.6) | failed | over 45 s | **0.4×** (5.33) | 21× (282) | **1.4×** (19.6) | **0.1×** (1.35) | **0.1×** (1.75) | - | - | failed |
| C14/gap/1e-3 | 20.8 | **1.1×** (23.6) | **0.3×** (6.39) | 2.8× (58.0) | 1.9× (38.6) | 10.0× (207) | 1.8× (36.9) | **0.7×** (15.0) | **0.4×** (8.96) | 5.8× (121) | 1.7× (36.3) | 2.3× (47.8) | **0.7×** (15.0) | **0.5×** (10.4) | **0.4×** (8.08) | **0.8×** (16.3) | **0.1×** (3.06) | 9.1× (190) | **0.5×** (9.59) | **0.0×** (0.73) | **0.0×** (0.96) | - | - | 5.7× (118) |
| C14/overlap/1e-3 | 20.2 | **1.2×** (23.5) | **0.4×** (7.14) | 2.7× (53.5) | 3.0× (61.3) | 9.5× (191) | 2.0× (39.7) | **0.8×** (15.4) | **0.4×** (8.98) | 4.2× (85.7) | 1.8× (36.3) | 2.0× (41.3) | **0.7×** (15.0) | **0.9×** (18.4) | **0.7×** (13.5) | **1.0×** (20.7) | **0.2×** (4.12) | 12× (237) | **0.7×** (14.2) | **0.1×** (1.06) | **0.1×** (1.34) | - | - | 6.8× (138) |
| C14/step/1e-3 | 13.7 | 2.1× (29.3) | **0.4×** (5.44) | 2.8× (38.7) | 2.9× (40.2) | 19× (254) | 3.5× (47.9) | **1.2×** (17.0) | **0.7×** (9.39) | 4.5× (61.2) | 5.3× (72.2) | 4.1× (56.9) | 2.1× (29.0) | **1.2×** (16.8) | failed | failed | **0.4×** (5.72) | 21× (291) | **1.4×** (19.7) | **0.1×** (1.45) | **0.1×** (1.85) | - | - | 11× (150) |
| C15/plate32 | 3,884 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C15/ball | 202 | 1.5× (306) | - | 1.6× (321) | **1.0×** (202) |  | **1.1×** (229) | 1.6× (320) | **0.7×** (152) | wrong | 4.2× (849) | failed | 4.1× (836) | - | failed | failed | - | - | - | - | - | - | - | - |
| C15/ring | 292 | **1.1×** (321) | - | **1.1×** (315) | **1.2×** (343) | 1.8× (518) | **0.9×** (254) | **1.1×** (328) | **1.1×** (318) | wrong | 2.8× (820) | - | 3.1× (898) | - | failed | failed | - | - | - | - | - | - | - | - |
| C15/slab | 221 | 1.8× (405) | - | - | - | - | - | - | - | - | - | - | 4.7× (1,040) | - | - | - | - | - | - | - | - | - | - | - |
| C15/rounded-block | no function | 219 | - | 84.6 | 90.8 |  | 137 | 98.5 | 592 | wrong | 260 | - | 270 | - | - | - | - | - | - | - | - | - | - | - |
| C15/bracket | no function | 152 | - | 44.7 | 74.9 | 412 | 89.4 | failed | failed | wrong | 283 | - | 250 | - | - | - | - | - | - | - | - | - | - | - |
| C16/mass/plate32 | 0.30 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C16/mass/bracket | no function | 0.000 | - | 0.42 | 0.63 | 2.10 | 44.1 | failed | failed | 54.3 | wrong | - | 115 | - | - | - | - | - | - | - | - | - | - | - |
| C16/points/plate10 | 0.20 | over 55 s |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/plate10 | 0.17 | over 55 s |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C16/points/ring | 0.20 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/ring | 0.26 | 0.000 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C16/points/bracket | no function |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/bracket | no function |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C17/export | 0.29 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C17/import | 3,679 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C19/boxes | 0.20 | 0.008 | 0.008 | 0.42 | - | - | 170× (34.7) | - | - | - | - | - | 61× (12.5) | - | - | - | - | - | - | - | - | - | - | - |
| C19/boxes/again | 0.20 | 0.008 | 0.008 | 0.42 | - | - | 170× (34.7) | - | - | - | - | - | 61× (12.5) | - | - | - | - | - | - | - | - | - | - | - |
| C19/rods | 0.20 | 0.008 | 0.000 | 0.58 | - | - | 43× (8.82) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/rods/again | 0.20 | 0.008 | 0.000 | 0.37 | - | - | 20× (4.07) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/rings | 0.20 | 0.008 | over 40 s | 0.52 | - | - | 15× (3.15) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/rings/again | 0.20 | 0.008 | over 40 s | 0.52 | - | - | 12× (2.50) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/cone-ring | 0.20 | 0.008 |  | 0.52 | - | - | 11× (2.21) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/cone-ring/again | 0.20 | 0.008 |  | 0.52 | - | - | 11× (2.21) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ball | 0.20 | 0.008 | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ball/again | 0.20 | 0.008 | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ring | 0.20 | 0.008 | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ring/again | 0.20 | 0.000 | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-slab | 0.20 | 0.000 | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-slab/again | 0.20 | 0.000 | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/plate10-pin | 0.30 | 0.000 |  | 0.52 | - | - |  | - | - | - | - | over 45 s | wrong | - | - | - | - | over 45 s | - | - | - | - | - | - |
| C19/plate10-pin/again | 0.30 | 0.000 |  | 0.52 | - | - |  | - | - | - | - | over 45 s | wrong | - | - | - | - | over 45 s | - | - | - | - | - | - |
| C19/plate10-plate10 | 0.20 | 0.000 |  |  |  |  |  |  |  |  |  | over 45 s |  |  |  |  |  |  |  |  |  |  |  |  |
| C19/plate10-plate10/again | 0.20 |  | over 40 s |  | - | - | over 45 s | - | - | - | - | over 45 s | 3,299× (673) | - | - | - | - | over 45 s | - | - | - | - | - | - |
| C19/random | 0.20 | wrong |  |  |  |  |  |  |  |  |  | - |  |  |  |  |  |  |  |  |  |  |  |  |
| C20/assembly1000 | 0.22 | 0.000 |  |  |  |  |  |  |  |  |  |  | - |  |  |  |  |  |  |  |  |  |  |  |
| C21/block-hole | 0.20 | 13× (2.62) | - | 0.42 | 0.63 | - | 116× (23.6) | - | - | - | - | - | wrong | - | failed | - | - | - | - | - | - | - | - | - |
| C21/torus | 0.20 | 425× (86.7) | - | 0.62 | 0.63 | - | 269× (54.9) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C21/plate32 | 0.20 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C21/plate32-across | 0.20 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C21/menger2 | 0.20 | 212× (43.3) | - |  | 219× (44.6) | - | 5,756× (1,174) | - | - | - | - | failed | 6,141× (1,253) | - | - | - | - | - | - | - | - | - | - | - |
| C21/slab | 0.20 | 477× (97.4) | - | - | - | - | - | - | - | - | - | - | 772× (157) | - | - | - | - | - | - | - | - | - | - | - |
| C22/block-hole | 28.3 | **0.9×** (25.2) | 8.0× (227) | 2.5× (71.3) | 2.6× (74.7) | 5.7× (161) | **1.2×** (34.1) | - | - | - | - | - | **1.1×** (30.0) | - | failed | - | - | - | - | - | - | - | - | - |
| C22/torus | 36.4 | **1.1×** (38.3) | 200× (7,273) | 17× (628) | 9.8× (357) | 13× (457) | 3.4× (125) | - | - | - | - | - | 2.2× (80.0) | - | - | - | - | - | - | - | - | - | - | - |
| C22/plate32 | 5,391 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C22/plate32-across | 2,747 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C22/menger2 | 948 | **1.1×** (1,047) | **0.4×** (368) | 4.2× (4,026) | 1.7× (1,636) |  | 1.6× (1,536) | - | - | - | - | failed | **1.2×** (1,167) | - | - | - | - | - | - | - | - | - | - | - |
| C22/slab | 126 | **0.5×** (58.7) | - | - | - | - | - | - | - | - | - | - | 2.4× (302) | - | - | - | - | - | - | - | - | - | - | - |
| C23/H50/build | 191 | **1.4×** (276) |  | 6.2× (1,194) | 3.5× (669) | over 45 s |  | **1.1×** (212) | over 20 s | 5.7× (1,086) | 48× (9,263) | failed | 21× (4,020) | over 45 s | failed | failed | - | over 45 s | over 45 s | failed | over 45 s | - | - |  |
| C23/H50/change | 191 | **1.4×** (276) |  | 6.2× (1,194) | 3.5× (669) | over 45 s |  | **1.1×** (212) |  | 5.7× (1,086) | 34× (6,564) | failed | 21× (4,020) | over 45 s | failed | failed | - | over 45 s | failed | failed | over 45 s | - | - |  |
| C23/H100/build | 373 | **1.5×** (548) |  | 6.6× (2,453) |  | over 45 s | over 45 s | **1.0×** (360) |  |  | 68× (25,258) | failed | 36× (13,512) | over 45 s | failed | failed | - | over 45 s | over 45 s | failed | over 45 s | - | - |  |
| C23/H100/change | 373 |  |  | 6.6× (2,453) | 2.7× (1,015) | over 45 s | over 45 s |  |  |  | 68× (25,500) | failed | 47× (17,651) | over 45 s | failed | failed | - | over 45 s | failed | failed | over 45 s | - | - |  |
| C23/H200/build | 737 |  |  |  |  | over 45 s |  |  |  |  |  | failed | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C23/H200/change | 737 | over 55 s |  |  |  | over 45 s |  |  |  |  |  | failed | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C24/place | 171 | **0.9×** (149) |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C24/mass | 0.20 | 0.000 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C25/field-box | 114 | **0.8×** (91.5) | - | 33× (3,752) | **0.4×** (47.7) | - | - | - | - | - | - | - | 4.9× (561) | - | - | - | - | - | - | - | - | - | - | - |
| C25/field-field | 221 | **0.5×** (108) | - | 33× (7,246) | **0.7×** (145) | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C25/field+field | 245 | **0.6×** (144) | - | 30× (7,268) | **0.6×** (147) | - | - | - | - | - | - | - | 15× (3,660) | - | - | - | - | - | - | - | - | - | - | - |
| C26/grid3 | 13.8 | 7.8× (108) | 1.8× (24.4) | 2.1× (28.7) | 3.1× (43.2) | 117× (1,608) |  | 3.6× (49.8) | - | 5.4× (74.6) | - | - | 14× (193) | - | - | - | - | 7.4× (102) | 3.1× (42.1) | **0.2×** (2.58) | - | - | - | - |
| C26/grid7x4x4 | 10.9 | 27× (291) | 6.9× (75.5) |  | 7.3× (79.5) | 571× (6,225) | over 45 s |  | - | 6.8× (74.7) | - | - |  | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C26/grid6 | 11.1 | 40× (440) | 11× (122) |  |  |  | over 45 s |  | - | 6.7× (74.7) | - | - |  | - | - | - | - |  | - | - | - | - | - | - |
| C26/grid10 | 14.0 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C26/wall6 | 52.8 | 5.0× (266) | **1.4×** (73.1) | 2.9× (154) | 2.7× (140) | 36× (1,916) | 16× (862) | 2.1× (111) | - | 11× (561) | - | - | 4.3× (229) | - | - | - | - | 6.6× (346) | - | - | - | - | - | - |
| C26/wall20 | 160 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C27/read/bracket-5 | 25.4 | **0.9×** (23.1) | - | 2.7× (68.1) | 8.3× (211) |  | **0.9×** (23.5) | **0.4×** (10.5) | - | - | failed | failed | **0.4×** (9.99) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/bracket-5 | 26.4 | **1.0×** (27.7) | - | 23× (619) | 8.6× (228) |  | **1.2×** (30.8) | **0.6×** (16.4) | - | - | failed | failed | **0.7×** (17.5) | over 45 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/bracket-6 | 25.4 | **0.9×** (23.1) | - | 2.7× (68.0) | 7.5× (190) | over 45 s | **0.9×** (21.8) | **0.4×** (10.5) | - | - | failed | failed | **0.4×** (9.99) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/bracket-6 | 26.4 | **1.0×** (27.7) | - | 23× (619) | 7.8× (207) | over 45 s | **1.1×** (29.4) | **0.6×** (16.4) | - | - | failed | failed | **0.7×** (17.5) | over 45 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/wavy-5 | 108 | **0.7×** (78.5) | - | **1.3×** (140) | 7.0× (755) | 3.4× (367) |  | **0.7×** (80.7) | - | - | failed | failed | **0.6×** (60.3) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/wavy-5 | 134 | **0.7×** (91.6) | - | 15× (2,012) | 4.5× (606) | 7.6× (1,017) |  | **0.8×** (112) | - | - | failed | failed | 10× (1,383) | over 45 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/wavy-6 | 108 | **0.7×** (78.5) | - | **1.3×** (139) | 9.4× (1,011) | 3.3× (353) |  | **0.7×** (80.8) | - | - | failed | failed | **0.6×** (60.3) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/wavy-6 | 134 | **0.7×** (91.6) | - | 15× (2,008) | 6.4× (861) |  |  | **0.8×** (112) | - | - | failed | failed | 10× (1,384) | over 45 s | - | - | - | - | - | - | - | - | - | - |
| C28/crossing | 1.86 | 3.9× (7.30) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C28/roof | 1.81 | 6.0× (10.9) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |

