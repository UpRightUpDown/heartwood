# Heartwood and the others

**Some of these numbers come from quick runs on a busy machine. They only show where to look.**

Windows 11, 12 threads. During 2681 of 3540 timings other programs kept more than one core busy.

## The goal, case by case

A case counts when Heartwood and at least one other kernel get it right. The closest of the others decides.
The second line of each measure leaves out the kernels that work on triangles.

| Measure | Others | Cases | At least 1.5 times ahead | Ahead by less | Behind |
|---|---|---:|---:|---:|---:|
| Processor time on one thread, least of the runs | all | 111 | 86 | 14 | 11 |
| Processor time on one thread, least of the runs | with exact surfaces | 110 | 103 | 1 | 6 |
| Time on the wall with as many threads as the kernel likes, least of the runs | all | 112 | 91 | 12 | 9 |
| Time on the wall with as many threads as the kernel likes, least of the runs | with exact surfaces | 110 | 105 | 1 | 4 |
| Memory by which the process grows at its peak, on one thread | all | 100 | 87 | 2 | 11 |
| Memory by which the process grows at its peak, on one thread | with exact surfaces | 100 | 91 | 4 | 5 |
| Memory that a result adds while the solids that it came from are still there | all | 79 | 14 | 9 | 56 |
| Memory that a result adds while the solids that it came from are still there | with exact surfaces | 79 | 15 | 12 | 52 |
| Memory of a result once the solids that it came from are gone | all | 69 | 12 | 18 | 39 |
| Memory of a result once the solids that it came from are gone | with exact surfaces | 69 | 14 | 26 | 29 |

## Where Heartwood needs more than two thirds of another kernel

### Processor time on one thread, least of the runs

| Case | Heartwood in ms | The others, with ms in brackets |
|---|---:|---|
| C21/menger2 | 0.81 | brepkit 4.12.12 0.17× (0.14) |
| C27/read/wavy-6 | 4.09 | brepkit 4.12.12 0.48× (1.95) |
| C14/step/1e-7 | 0.26 | Manifold 4.0.0 0.49× (0.13), SolveSpace (1afc496) 1.39× (0.37) |
| C27/read/wavy-5 | 3.92 | brepkit 4.12.12 0.59× (2.31) |
| C25/field-field | 6.61 | next.BREP 0.40.0 0.76× (5.00) |
| C25/field+field | 6.62 | next.BREP 0.40.0 0.76× (5.04) |
| C14/step/1e-9 | 0.17 | Manifold 4.0.0 0.80× (0.13) |
| C14/gap/1e-7 | 0.086 | Cherchi et al. (7bd6c26) 0.82× (0.071), CGAL 6.2.1 corefinement 0.91× (0.079), Manifold 4.0.0 1.25× (0.11) |
| C14/gap/1e-9 | 0.085 | Cherchi et al. (7bd6c26) 0.83× (0.070), CGAL 6.2.1 corefinement 0.95× (0.080) |
| C1 | 0.042 | remus 2026.2.2 0.92× (0.038) |
| C14/overlap/1e-3 | 0.12 | Manifold 4.0.0 0.95× (0.11) |
| C14/gap/1e-3 | 0.072 | Cherchi et al. (7bd6c26) 1.00× (0.072), CGAL 6.2.1 corefinement 1.10× (0.079), Manifold 4.0.0 1.38× (0.099) |
| C26/grid3 | 4.41 | Cherchi et al. (7bd6c26) 1.00× (4.43) |
| C14/overlap/1e-5 | 0.11 | Manifold 4.0.0 1.02× (0.11) |
| C14/step/1e-3 | 0.16 | Manifold 4.0.0 1.05× (0.17) |
| C3 | 0.093 | Manifold 4.0.0 1.11× (0.10) |
| C14/gap/1e-5 | 0.064 | Cherchi et al. (7bd6c26) 1.11× (0.071), Manifold 4.0.0 1.15× (0.073), CGAL 6.2.1 corefinement 1.23× (0.079) |
| C2 | 0.10 | Manifold 4.0.0 1.17× (0.12) |
| C14/overlap/1e-7 | 0.087 | Manifold 4.0.0 1.20× (0.11) |
| C14/overlap/1e-9 | 0.089 | Manifold 4.0.0 1.23× (0.11) |
| C9/L1/multi | 0.59 | Manifold 4.0.0 1.23× (0.73) |
| C9/L1/seq | 0.59 | Manifold 4.0.0 1.25× (0.73) |
| C9/L2/multi | 10.3 | Manifold 4.0.0 1.36× (14.1) |
| C14/step/1e-5 | 0.16 | Manifold 4.0.0 1.40× (0.22) |
| C26/wall6 | 5.94 | Manifold 4.0.0 1.47× (8.76) |

### Time on the wall with as many threads as the kernel likes, least of the runs

| Case | Heartwood in ms | The others, with ms in brackets |
|---|---:|---|
| C21/menger2 | 0.57 | brepkit 4.12.12 0.27× (0.15) |
| C9/L3/seq | 343 | Manifold 4.0.0 0.41× (140) |
| C14/step/1e-7 | 0.18 | Manifold 4.0.0 0.76× (0.14) |
| C25/field-field | 5.81 | next.BREP 0.40.0 0.84× (4.88) |
| C27/read/wavy-6 | 2.84 | brepkit 4.12.12 0.88× (2.48) |
| C26/wall20 | 28.0 | Manifold 4.0.0 0.93× (26.0) |
| C14/gap/1e-9 | 0.086 | Cherchi et al. (7bd6c26) 0.93× (0.080), CGAL 6.2.1 corefinement 1.04× (0.090) |
| C9/L2/seq | 12.1 | Manifold 4.0.0 0.94× (11.3) |
| C1 | 0.046 | remus 2026.2.2 0.94× (0.043) |
| C25/field+field | 4.34 | next.BREP 0.40.0 1.13× (4.91) |
| C14/overlap/1e-5 | 0.10 | Manifold 4.0.0 1.16× (0.12) |
| C14/overlap/1e-3 | 0.11 | Manifold 4.0.0 1.18× (0.13) |
| C14/gap/1e-3 | 0.070 | Cherchi et al. (7bd6c26) 1.18× (0.083), CGAL 6.2.1 corefinement 1.27× (0.089) |
| C3 | 0.096 | Manifold 4.0.0 1.18× (0.11) |
| C14/gap/1e-7 | 0.067 | Cherchi et al. (7bd6c26) 1.21× (0.081), CGAL 6.2.1 corefinement 1.32× (0.089) |
| C26/grid6 | 11.3 | Manifold 4.0.0 1.22× (13.7) |
| C14/step/1e-9 | 0.11 | Manifold 4.0.0 1.26× (0.14) |
| C14/step/1e-3 | 0.13 | Manifold 4.0.0 1.38× (0.18) |
| C2 | 0.093 | Manifold 4.0.0 1.38× (0.13) |
| C14/overlap/1e-9 | 0.087 | Manifold 4.0.0 1.43× (0.12) |
| C14/gap/1e-5 | 0.055 | Cherchi et al. (7bd6c26) 1.47× (0.081) |

### Memory by which the process grows at its peak, on one thread

| Case | Heartwood in MB | The others, with MB in brackets |
|---|---:|---|
| C16/rays/ring | 11.5 | brepkit 4.12.12 0.00× (0.000), OpenCASCADE 8.0.1 0.02× (0.27) |
| C16/rays/plate10 | 19.1 | brepkit 4.12.12 0.01× (0.20) |
| C16/points/ring | 3.85 | brepkit 4.12.12 0.02× (0.074), OpenCASCADE 8.0.1 0.04× (0.14) |
| C21/menger2 | 0.34 | brepkit 4.12.12 0.04× (0.012) |
| C16/points/plate10 | 3.76 | brepkit 4.12.12 0.07× (0.27) |
| C26/grid3 | 1.03 | geogram 1.10.2 0.12× (0.13), Cherchi et al. (7bd6c26) 0.22× (0.23), Manifold 4.0.0 0.33× (0.34), CGAL 6.2.1 Nef polyhedra 0.83× (0.86) |
| C26/wall6 | 1.30 | Manifold 4.0.0 0.35× (0.46), CGAL 6.2.1 Nef polyhedra 0.72× (0.93) |
| C9/L2/seq | 2.36 | Manifold 4.0.0 0.37× (0.87), geogram 1.10.2 0.60× (1.41), anvil-brep 0.2.0 1.10× (2.58) |
| C22/menger2 | 1.12 | Manifold 4.0.0 0.50× (0.56), OpenCASCADE 8.0.1 1.16× (1.30) |
| C9/L2/multi | 2.77 | Manifold 4.0.0 0.57× (1.58), geogram 1.10.2 0.87× (2.41) |
| C26/grid6 | 2.72 | Manifold 4.0.0 0.60× (1.63) |
| C27/read/wavy-6 | 0.60 | brepkit 4.12.12 1.10× (0.66) |
| C15/ball | 1.13 | anvil-brep 0.2.0 1.16× (1.31) |

### Memory that a result adds while the solids that it came from are still there

| Case | Heartwood in kB | The others, with kB in brackets |
|---|---:|---|
| C15/plate32 | 3,884 | OpenCASCADE 8.0.1 0.00× (0.000), brepkit 4.12.12 1.00× (3,883) |
| C15/ring | 292 | OpenCASCADE 8.0.1 0.00× (0.008), arris 0.15.0 0.79× (231), springrep 2.6.1 1.08× (315), anvil-brep 0.2.0 1.09× (318), cad-kernel 0.42.1 1.12× (328), next.BREP 0.40.0 1.17× (342) |
| C15/slab | 221 | OpenCASCADE 8.0.1 0.00× (0.008) |
| C15/ball | 202 | OpenCASCADE 8.0.1 0.00× (0.008), anvil-brep 0.2.0 0.75× (152), next.BREP 0.40.0 1.00× (202), arris 0.15.0 1.03× (208) |
| C10/cyl+cyl-tangent | 4.86 | arris 0.15.0 0.03× (0.15), OpenCASCADE 8.0.1 0.76× (3.67), anvil-brep 0.2.0 0.81× (3.94), cad-kernel 0.42.1 1.40× (6.82) |
| C14/gap/1e-5 | 6.24 | arris 0.15.0 0.03× (0.22), OpenCASCADE 8.0.1 0.03× (0.22), Cherchi et al. (7bd6c26) 0.12× (0.73), libigl 2.6.3 0.17× (1.03), CGAL 6.2.1 corefinement 0.49× (3.07), Manifold 4.0.0 1.03× (6.45), truck (32d7780) 1.28× (7.98) |
| C14/gap/1e-3 | 6.23 | OpenCASCADE 8.0.1 0.03× (0.22), Cherchi et al. (7bd6c26) 0.12× (0.73), libigl 2.6.3 0.17× (1.03), arris 0.15.0 0.37× (2.30), CGAL 6.2.1 corefinement 0.49× (3.06), Manifold 4.0.0 1.04× (6.45), truck (32d7780) 1.28× (7.98), anvil-brep 0.2.0 1.42× (8.86) |
| C2 | 17.6 | Cherchi et al. (7bd6c26) 0.05× (0.97), libigl 2.6.3 0.08× (1.42), CGAL 6.2.1 corefinement 0.23× (4.12), arris 0.15.0 0.40× (7.03), Manifold 4.0.0 0.51× (8.90), anvil-brep 0.2.0 0.53× (9.34), OpenCASCADE 8.0.1 0.63× (11.0), geogram 1.10.2 0.70× (12.4), truck (32d7780) 0.73× (12.9), brepkit 4.12.12 0.74× (13.1), cad-kernel 0.42.1 0.96× (17.0), vcad-kernel 0.10.0 1.05× (18.4), monstertruck 0.4.3 1.47× (25.9) |
| C9/L1/multi | 45.9 | Cherchi et al. (7bd6c26) 0.09× (4.18), Manifold 4.0.0 0.46× (21.1), cad-kernel 0.42.1 0.76× (34.9), arris 0.15.0 0.86× (39.3), brepkit 4.12.12 1.03× (47.4), OpenCASCADE 8.0.1 1.19× (54.8), geogram 1.10.2 1.20× (55.0) |
| C9/L2/multi | 674 | Cherchi et al. (7bd6c26) 0.10× (64.5), Manifold 4.0.0 0.41× (274), cad-kernel 0.42.1 0.71× (482), arris 0.15.0 0.93× (624), OpenCASCADE 8.0.1 1.25× (843), geogram 1.10.2 1.28× (863), brepkit 4.12.12 1.35× (907) |
| C14/overlap/1e-5 | 10.4 | Cherchi et al. (7bd6c26) 0.10× (1.06), libigl 2.6.3 0.15× (1.55), CGAL 6.2.1 corefinement 0.40× (4.12), arris 0.15.0 0.61× (6.41), Manifold 4.0.0 0.69× (7.20), OpenCASCADE 8.0.1 0.76× (7.91), anvil-brep 0.2.0 0.85× (8.89), truck (32d7780) 1.20× (12.5), brepkit 4.12.12 1.29× (13.5), geogram 1.10.2 1.36× (14.2), cad-kernel 0.42.1 1.45× (15.1) |
| C14/overlap/1e-3 | 10.4 | Cherchi et al. (7bd6c26) 0.10× (1.06), libigl 2.6.3 0.15× (1.55), CGAL 6.2.1 corefinement 0.40× (4.12), arris 0.15.0 0.61× (6.41), Manifold 4.0.0 0.69× (7.20), OpenCASCADE 8.0.1 0.76× (7.91), anvil-brep 0.2.0 0.85× (8.89), brepkit 4.12.12 1.17× (12.2), truck (32d7780) 1.29× (13.4), geogram 1.10.2 1.36× (14.2), cad-kernel 0.42.1 1.45× (15.1) |
| C14/gap/1e-9 | 6.75 | Cherchi et al. (7bd6c26) 0.11× (0.73), libigl 2.6.3 0.15× (1.03), OpenCASCADE 8.0.1 0.19× (1.29), CGAL 6.2.1 corefinement 0.45× (3.06), arris 0.15.0 0.79× (5.32), Manifold 4.0.0 1.07× (7.20), truck (32d7780) 1.18× (7.98), anvil-brep 0.2.0 1.32× (8.89), geogram 1.10.2 1.42× (9.59) |
| C14/gap/1e-7 | 6.75 | Cherchi et al. (7bd6c26) 0.11× (0.73), libigl 2.6.3 0.15× (1.03), OpenCASCADE 8.0.1 0.19× (1.29), CGAL 6.2.1 corefinement 0.45× (3.06), Manifold 4.0.0 1.07× (7.20), brepkit 4.12.12 1.18× (7.93), truck (32d7780) 1.18× (7.98), anvil-brep 0.2.0 1.32× (8.89), geogram 1.10.2 1.42× (9.59) |
| C8/sphere+sphere | 5.21 | brepkit 4.12.12 0.15× (0.77), anvil-brep 0.2.0 0.46× (2.42), cad-kernel 0.42.1 1.16× (6.02), remus 2026.2.2 1.22× (6.38) |
| C14/step/1e-5 | 9.16 | Cherchi et al. (7bd6c26) 0.15× (1.35), libigl 2.6.3 0.22× (2.00), CGAL 6.2.1 corefinement 0.58× (5.33), Manifold 4.0.0 0.60× (5.50), arris 0.15.0 1.25× (11.5), vcad-kernel 0.10.0 1.26× (11.6), OpenCASCADE 8.0.1 1.48× (13.5) |
| C3 | 8.60 | libigl 2.6.3 0.15× (1.27), CGAL 6.2.1 corefinement 0.45× (3.87), OpenCASCADE 8.0.1 0.48× (4.15), arris 0.15.0 0.61× (5.26), Manifold 4.0.0 0.84× (7.20), anvil-brep 0.2.0 1.03× (8.90), geogram 1.10.2 1.41× (12.2) |
| C14/overlap/1e-7 | 6.75 | Cherchi et al. (7bd6c26) 0.16× (1.06), OpenCASCADE 8.0.1 0.19× (1.29), libigl 2.6.3 0.23× (1.55), CGAL 6.2.1 corefinement 0.61× (4.12), arris 0.15.0 0.87× (5.87), Manifold 4.0.0 1.07× (7.20), brepkit 4.12.12 1.31× (8.81), anvil-brep 0.2.0 1.32× (8.89) |
| C14/overlap/1e-9 | 6.75 | Cherchi et al. (7bd6c26) 0.16× (1.06), OpenCASCADE 8.0.1 0.19× (1.29), libigl 2.6.3 0.23× (1.55), CGAL 6.2.1 corefinement 0.61× (4.12), arris 0.15.0 0.87× (5.87), Manifold 4.0.0 1.07× (7.20), anvil-brep 0.2.0 1.32× (8.89) |
| C14/step/1e-3 | 9.15 | Cherchi et al. (7bd6c26) 0.16× (1.45), libigl 2.6.3 0.23× (2.15), Manifold 4.0.0 0.60× (5.50), CGAL 6.2.1 corefinement 0.63× (5.72), anvil-brep 0.2.0 1.02× (9.30), brepkit 4.12.12 1.10× (10.1), arris 0.15.0 1.25× (11.5), OpenCASCADE 8.0.1 1.48× (13.5) |
| C9/L1/seq | 45.9 | libigl 2.6.3 0.17× (7.84), Manifold 4.0.0 0.46× (21.1), anvil-brep 0.2.0 0.61× (28.0), geogram 1.10.2 0.75× (34.2), cad-kernel 0.42.1 1.00× (45.8), arris 0.15.0 1.03× (47.3), OpenCASCADE 8.0.1 1.21× (55.8), brepkit 4.12.12 1.23× (56.4) |
| C8/torus-box | 6.76 | brepkit 4.12.12 0.18× (1.18), arris 0.15.0 0.22× (1.50), anvil-brep 0.2.0 0.36× (2.43), OpenCASCADE 8.0.1 0.38× (2.58), cad-kernel 0.42.1 0.44× (2.94) |
| C10/tangent-boss | 8.63 | arris 0.15.0 0.18× (1.54), OpenCASCADE 8.0.1 0.49× (4.27), brepkit 4.12.12 0.77× (6.63), anvil-brep 0.2.0 0.83× (7.15), cad-kernel 0.42.1 1.33× (11.5) |
| C14/step/1e-9 | 6.63 | Cherchi et al. (7bd6c26) 0.18× (1.21), libigl 2.6.3 0.27× (1.79), Manifold 4.0.0 0.57× (3.81), CGAL 6.2.1 corefinement 0.63× (4.21), arris 0.15.0 0.97× (6.42), anvil-brep 0.2.0 1.34× (8.86), brepkit 4.12.12 1.41× (9.38) |
| C8/sphere-box | 8.23 | arris 0.15.0 0.18× (1.50), anvil-brep 0.2.0 0.39× (3.25), cad-kernel 0.42.1 0.75× (6.21), brepkit 4.12.12 0.76× (6.22), OpenCASCADE 8.0.1 0.77× (6.30) |
| C26/grid3 | 13.7 | Cherchi et al. (7bd6c26) 0.19× (2.58) |
| C14/step/1e-7 | 6.64 | Cherchi et al. (7bd6c26) 0.20× (1.35), libigl 2.6.3 0.30× (2.00), Manifold 4.0.0 0.57× (3.81), CGAL 6.2.1 corefinement 0.80× (5.33), anvil-brep 0.2.0 1.33× (8.86), brepkit 4.12.12 1.48× (9.86) |
| C9/L2/seq | 682 | libigl 2.6.3 0.27× (184), geogram 1.10.2 0.35× (241), Manifold 4.0.0 0.39× (268), anvil-brep 0.2.0 0.41× (280), cad-kernel 0.42.1 0.76× (522), OpenCASCADE 8.0.1 1.27× (864), arris 0.15.0 1.42× (969) |
| C1 | 4.67 | arris 0.15.0 0.29× (1.36), OpenCASCADE 8.0.1 0.85× (3.99), anvil-brep 0.2.0 1.04× (4.86), brepkit 4.12.12 1.40× (6.57) |
| C8/torus*cylinder | 35.4 | brepkit 4.12.12 0.30× (10.8), arris 0.15.0 0.63× (22.3), OpenCASCADE 8.0.1 1.04× (36.7) |
| C6/common | 10.5 | brepkit 4.12.12 0.31× (3.29), anvil-brep 0.2.0 0.43× (4.53), cad-kernel 0.42.1 0.78× (8.16), arris 0.15.0 0.99× (10.4), remus 2026.2.2 1.29× (13.6), springrep 2.6.1 1.39× (14.7) |
| C22/block-hole | 22.8 | arris 0.15.0 0.35× (7.99), OpenCASCADE 8.0.1 0.65× (14.9), brepkit 4.12.12 0.90× (20.5) |
| C17/import | 3,675 | brepkit 4.12.12 0.36× (1,331) |
| C27/cut/bracket-6 | 4.82 | arris 0.15.0 0.36× (1.75), OpenCASCADE 8.0.1 0.91× (4.38) |
| C27/cut/bracket-5 | 4.82 | arris 0.15.0 0.36× (1.75), OpenCASCADE 8.0.1 0.91× (4.38) |
| C10/cyl-cyl-inner-tangent | 7.47 | OpenCASCADE 8.0.1 0.41× (3.03), cad-kernel 0.42.1 0.51× (3.78) |
| C6/fuse | 11.0 | anvil-brep 0.2.0 0.44× (4.82), brepkit 4.12.12 0.60× (6.57), cad-kernel 0.42.1 0.80× (8.81), arris 0.15.0 0.96× (10.6) |
| C27/read/bracket-6 | 23.2 | cad-kernel 0.42.1 0.44× (10.2), brepkit 4.12.12 0.54× (12.5), arris 0.15.0 0.93× (21.6), OpenCASCADE 8.0.1 0.99× (23.1) |
| C27/read/bracket-5 | 20.4 | cad-kernel 0.42.1 0.50× (10.2), brepkit 4.12.12 0.59× (12.1), arris 0.15.0 1.01× (20.7), OpenCASCADE 8.0.1 1.13× (23.1) |
| C27/read/wavy-5 | 105 | brepkit 4.12.12 0.54× (57.1), OpenCASCADE 8.0.1 0.75× (78.5), cad-kernel 0.42.1 0.76× (80.4), springrep 2.6.1 1.33× (139) |
| C10/coincident-wall | 3.64 | arris 0.15.0 0.54× (1.98), OpenCASCADE 8.0.1 1.26× (4.59) |
| C27/read/wavy-6 | 105 | brepkit 4.12.12 0.56× (59.0), OpenCASCADE 8.0.1 0.75× (78.5), cad-kernel 0.42.1 0.76× (80.4), springrep 2.6.1 1.32× (139) |
| C22/menger2 | 489 | OpenCASCADE 8.0.1 0.56× (276), Manifold 4.0.0 0.75× (369), arris 0.15.0 0.96× (467) |
| C4/N4/seq | 33.2 | anvil-brep 0.2.0 0.58× (19.2), cad-kernel 0.42.1 1.02× (33.9), OpenCASCADE 8.0.1 1.35× (44.8) |
| C4/N4/multi | 33.2 | brepkit 4.12.12 0.64× (21.3), cad-kernel 0.42.1 1.05× (35.0), arris 0.15.0 1.10× (36.5), OpenCASCADE 8.0.1 1.35× (44.8) |
| C26/wall6 | 36.3 | brepkit 4.12.12 0.73× (26.4) |
| C7 | 23.1 | brepkit 4.12.12 0.74× (17.0), arris 0.15.0 0.74× (17.2), remus 2026.2.2 0.92× (21.2), OpenCASCADE 8.0.1 1.21× (28.0) |
| C22/plate32-across | 544 | brepkit 4.12.12 0.74× (405) |
| C10/tangent-hole | 10.1 | brepkit 4.12.12 0.81× (8.14), OpenCASCADE 8.0.1 0.89× (8.99), cad-kernel 0.42.1 1.28× (12.9) |
| C4/N10/multi | 197 | brepkit 4.12.12 0.87× (172), OpenCASCADE 8.0.1 1.39× (273) |
| C4/N32/multi | 1,991 | brepkit 4.12.12 0.94× (1,868), OpenCASCADE 8.0.1 1.40× (2,787) |
| C22/slab | 46.5 | OpenCASCADE 8.0.1 0.97× (44.8) |
| C13/slab+slab | 49.8 | OpenCASCADE 8.0.1 0.97× (48.2) |
| C4/N10/seq | 197 | cad-kernel 0.42.1 0.98× (192), OpenCASCADE 8.0.1 1.39× (273) |
| C23/H50/change | 137 | OpenCASCADE 8.0.1 0.98× (134) |
| C23/H50/build | 147 | OpenCASCADE 8.0.1 0.99× (145), cad-kernel 0.42.1 1.44× (212) |
| C23/H100/change | 281 | OpenCASCADE 8.0.1 1.01× (283), cad-kernel 0.42.1 1.28× (360) |
| C23/H100/build | 291 | OpenCASCADE 8.0.1 1.01× (294), cad-kernel 0.42.1 1.24× (360) |
| C25/field+field | 53.9 | OpenCASCADE 8.0.1 1.02× (55.0) |
| C22/torus | 36.3 | OpenCASCADE 8.0.1 1.04× (37.6) |
| C27/cut/wavy-6 | 12.2 | OpenCASCADE 8.0.1 1.11× (13.6) |
| C27/cut/wavy-5 | 12.2 | OpenCASCADE 8.0.1 1.11× (13.6) |
| C8/cone-cylinder | 12.2 | brepkit 4.12.12 1.21× (14.8) |
| C25/field-field | 38.4 | OpenCASCADE 8.0.1 1.45× (55.8) |
| C13/slab-slab | 32.1 | OpenCASCADE 8.0.1 1.48× (47.5) |

### Memory of a result once the solids that it came from are gone

| Case | Heartwood in kB | The others, with kB in brackets |
|---|---:|---|
| C14/gap/1e-3 | 20.8 | Cherchi et al. (7bd6c26) 0.03× (0.73), libigl 2.6.3 0.05× (0.96), CGAL 6.2.1 corefinement 0.15× (3.06), Manifold 4.0.0 0.31× (6.39), geogram 1.10.2 0.46× (9.59), vcad-kernel 0.10.0 0.50× (10.4), monstertruck 0.4.3 0.78× (16.3), OpenCASCADE 8.0.1 1.14× (23.6) |
| C14/gap/1e-5 | 20.8 | Cherchi et al. (7bd6c26) 0.03× (0.73), libigl 2.6.3 0.05× (0.96), CGAL 6.2.1 corefinement 0.15× (3.06), Manifold 4.0.0 0.31× (6.39), geogram 1.10.2 0.46× (9.59), vcad-kernel 0.10.0 0.50× (10.4), monstertruck 0.4.3 0.78× (16.3), OpenCASCADE 8.0.1 1.14× (23.6) |
| C14/gap/1e-9 | 20.2 | Cherchi et al. (7bd6c26) 0.04× (0.73), libigl 2.6.3 0.05× (0.96), CGAL 6.2.1 corefinement 0.15× (3.06), Manifold 4.0.0 0.35× (7.14), geogram 1.10.2 0.48× (9.59), monstertruck 0.4.3 0.81× (16.3), vcad-kernel 0.10.0 0.90× (18.3), OpenCASCADE 8.0.1 1.18× (23.9) |
| C14/gap/1e-7 | 20.2 | Cherchi et al. (7bd6c26) 0.04× (0.73), libigl 2.6.3 0.05× (0.96), CGAL 6.2.1 corefinement 0.15× (3.06), Manifold 4.0.0 0.35× (7.14), geogram 1.10.2 0.48× (9.59), monstertruck 0.4.3 0.81× (16.3), vcad-kernel 0.10.0 0.91× (18.3), OpenCASCADE 8.0.1 1.18× (23.9) |
| C2 | 24.0 | Cherchi et al. (7bd6c26) 0.04× (0.97), libigl 2.6.3 0.06× (1.32), CGAL 6.2.1 corefinement 0.17× (4.12), Manifold 4.0.0 0.37× (8.84), geogram 1.10.2 0.51× (12.4), vcad-kernel 0.10.0 0.77× (18.4), monstertruck 0.4.3 1.08× (25.9), OpenCASCADE 8.0.1 1.19× (28.6) |
| C14/overlap/1e-7 | 20.2 | Cherchi et al. (7bd6c26) 0.05× (1.06), libigl 2.6.3 0.06× (1.22), CGAL 6.2.1 corefinement 0.20× (4.12), Manifold 4.0.0 0.35× (7.14), geogram 1.10.2 0.70× (14.2), vcad-kernel 0.10.0 0.90× (18.3), monstertruck 0.4.3 1.02× (20.6), OpenCASCADE 8.0.1 1.18× (23.9) |
| C14/overlap/1e-9 | 20.2 | Cherchi et al. (7bd6c26) 0.05× (1.06), libigl 2.6.3 0.06× (1.12), CGAL 6.2.1 corefinement 0.20× (4.12), Manifold 4.0.0 0.35× (7.14), geogram 1.10.2 0.70× (14.2), vcad-kernel 0.10.0 0.91× (18.3), monstertruck 0.4.3 1.02× (20.6), OpenCASCADE 8.0.1 1.18× (23.9) |
| C14/overlap/1e-5 | 20.2 | Cherchi et al. (7bd6c26) 0.05× (1.06), libigl 2.6.3 0.06× (1.22), CGAL 6.2.1 corefinement 0.20× (4.12), Manifold 4.0.0 0.35× (7.14), geogram 1.10.2 0.70× (14.2), vcad-kernel 0.10.0 0.91× (18.4), monstertruck 0.4.3 1.03× (20.7), OpenCASCADE 8.0.1 1.16× (23.5) |
| C14/overlap/1e-3 | 20.2 | Cherchi et al. (7bd6c26) 0.05× (1.06), libigl 2.6.3 0.07× (1.34), CGAL 6.2.1 corefinement 0.20× (4.12), Manifold 4.0.0 0.35× (7.14), geogram 1.10.2 0.70× (14.2), vcad-kernel 0.10.0 0.91× (18.4), monstertruck 0.4.3 1.03× (20.7), OpenCASCADE 8.0.1 1.16× (23.5) |
| C3 | 15.4 | libigl 2.6.3 0.08× (1.19), CGAL 6.2.1 corefinement 0.25× (3.87), Manifold 4.0.0 0.46× (7.14), geogram 1.10.2 0.79× (12.2), vcad-kernel 0.10.0 1.09× (16.8) |
| C9/L1/multi | 51.9 | Cherchi et al. (7bd6c26) 0.08× (4.18), Manifold 4.0.0 0.41× (21.1), geogram 1.10.2 1.06× (55.0), OpenCASCADE 8.0.1 1.29× (67.2) |
| C9/L2/multi | 680 | Cherchi et al. (7bd6c26) 0.09× (64.5), Manifold 4.0.0 0.40× (274), geogram 1.10.2 1.27× (863), OpenCASCADE 8.0.1 1.30× (882) |
| C14/step/1e-5 | 13.7 | Cherchi et al. (7bd6c26) 0.10× (1.35), libigl 2.6.3 0.13× (1.75), CGAL 6.2.1 corefinement 0.39× (5.33), Manifold 4.0.0 0.40× (5.44), vcad-kernel 0.10.0 0.84× (11.6), geogram 1.10.2 1.43× (19.6) |
| C14/step/1e-3 | 13.7 | Cherchi et al. (7bd6c26) 0.11× (1.45), libigl 2.6.3 0.14× (1.85), Manifold 4.0.0 0.40× (5.44), CGAL 6.2.1 corefinement 0.42× (5.72), vcad-kernel 0.10.0 1.23× (16.8), geogram 1.10.2 1.44× (19.7) |
| C14/step/1e-9 | 10.1 | Cherchi et al. (7bd6c26) 0.12× (1.21), libigl 2.6.3 0.16× (1.57), Manifold 4.0.0 0.37× (3.75), CGAL 6.2.1 corefinement 0.42× (4.21), vcad-kernel 0.10.0 1.02× (10.2) |
| C14/step/1e-7 | 10.1 | Cherchi et al. (7bd6c26) 0.13× (1.35), libigl 2.6.3 0.17× (1.75), Manifold 4.0.0 0.37× (3.75), CGAL 6.2.1 corefinement 0.53× (5.33), vcad-kernel 0.10.0 1.02× (10.2) |
| C9/L1/seq | 51.9 | libigl 2.6.3 0.15× (7.84), Manifold 4.0.0 0.41× (21.1), geogram 1.10.2 0.66× (34.2), OpenCASCADE 8.0.1 1.31× (68.2) |
| C26/grid3 | 13.8 | Cherchi et al. (7bd6c26) 0.19× (2.58) |
| C13/slab+slab | 232 | OpenCASCADE 8.0.1 0.34× (79.6) |
| C22/menger2 | 948 | Manifold 4.0.0 0.39× (368), OpenCASCADE 8.0.1 1.10× (1,047) |
| C9/L2/seq | 688 | Manifold 4.0.0 0.39× (268), OpenCASCADE 8.0.1 1.31× (902) |
| C13/slab-slab | 156 | OpenCASCADE 8.0.1 0.43× (67.4) |
| C22/slab | 126 | OpenCASCADE 8.0.1 0.47× (58.7) |
| C13/slab*slab | 114 | OpenCASCADE 8.0.1 0.48× (55.1) |
| C25/field-field | 221 | OpenCASCADE 8.0.1 0.49× (108) |
| C13/slab-box | 95.7 | OpenCASCADE 8.0.1 0.53× (50.8) |
| C25/field+field | 245 | OpenCASCADE 8.0.1 0.58× (144) |
| C8/torus-box | 6.86 | OpenCASCADE 8.0.1 0.59× (4.08) |
| C10/cyl-cyl-inner-tangent | 9.65 | OpenCASCADE 8.0.1 0.66× (6.42) |
| C27/cut/wavy-6 | 134 | OpenCASCADE 8.0.1 0.68× (91.6) |
| C27/cut/wavy-5 | 134 | OpenCASCADE 8.0.1 0.68× (91.6) |
| C27/read/wavy-6 | 105 | OpenCASCADE 8.0.1 0.75× (78.5) |
| C27/read/wavy-5 | 105 | OpenCASCADE 8.0.1 0.75× (78.5) |
| C25/field-box | 114 | OpenCASCADE 8.0.1 0.80× (91.5) |
| C7 | 27.8 | remus 2026.2.2 0.85× (23.7), OpenCASCADE 8.0.1 1.20× (33.4) |
| C22/block-hole | 28.3 | OpenCASCADE 8.0.1 0.89× (25.2) |
| C10/cyl+cyl-tangent | 9.78 | OpenCASCADE 8.0.1 0.94× (9.22), remus 2026.2.2 1.10× (10.8) |
| C27/read/bracket-6 | 23.2 | OpenCASCADE 8.0.1 0.99× (23.1) |
| C15/ball | 202 | next.BREP 0.40.0 1.00× (202) |
| C8/sphere-box | 8.31 | OpenCASCADE 8.0.1 1.00× (8.31) |
| C27/cut/bracket-6 | 26.4 | OpenCASCADE 8.0.1 1.05× (27.7) |
| C22/torus | 36.4 | OpenCASCADE 8.0.1 1.05× (38.3) |
| C8/torus*cylinder | 35.4 | OpenCASCADE 8.0.1 1.05× (37.3) |
| C15/ring | 292 | OpenCASCADE 8.0.1 1.10× (321), next.BREP 0.40.0 1.17× (343) |
| C27/cut/bracket-5 | 25.1 | OpenCASCADE 8.0.1 1.11× (27.7) |
| C27/read/bracket-5 | 20.4 | OpenCASCADE 8.0.1 1.13× (23.1) |
| C10/same-hole-again | 13.6 | OpenCASCADE 8.0.1 1.15× (15.6) |
| C10/tangent-boss | 13.7 | OpenCASCADE 8.0.1 1.23× (16.8), libigl 2.6.3 1.39× (19.1) |
| C1 | 11.5 | OpenCASCADE 8.0.1 1.29× (14.9) |
| C26/wall6 | 52.8 | Manifold 4.0.0 1.38× (73.1) |
| C6/common | 10.5 | remus 2026.2.2 1.38× (14.6) |
| C10/tangent-hole | 13.3 | OpenCASCADE 8.0.1 1.40× (18.6) |
| C6/fuse | 15.7 | OpenCASCADE 8.0.1 1.44× (22.5) |
| C23/H50/change | 191 | OpenCASCADE 8.0.1 1.45× (276) |
| C23/H50/build | 191 | OpenCASCADE 8.0.1 1.45× (276) |
| C4/N4/multi | 40.1 | OpenCASCADE 8.0.1 1.49× (59.9) |
| C4/N4/seq | 40.0 | OpenCASCADE 8.0.1 1.50× (59.9) |

## Each kernel in one line

The median of its factors against Heartwood, over the cases that both get right, with the number of cases in brackets. More than 1 means that Heartwood needs less.

| Kernel | Processor time | Time on the wall | Memory at the peak | Memory a result adds | Memory of a result alone |
|---|---:|---:|---:|---:|---:|
| OpenCASCADE 8.0.1 | 44× (105) | 39× (105) | 18× (77) | 1.0× (70) | 1.2× (65) |
| Manifold 4.0.0 | 19× (67) | 21× (72) | 29× (30) | 10× (47) | 8.0× (43) |
| springrep 2.6.1 | 25× (80) | 90× (80) | 14× (54) | 4.5× (61) |  |
| next.BREP 0.40.0 | 16× (63) | 23× (63) | 32× (41) | 4.4× (42) | 2.5× (42) |
| SolidCraft 0.69.1 (solidcore) | 123× (50) | 177× (50) | 31× (50) | 22× (50) | 12× (40) |
| arris 0.15.0 | 120× (52) | 286× (52) | 161× (39) | 0.9× (42) |  |
| cad-kernel 0.42.1 | 14× (54) | 18× (54) | 6.6× (24) | 1.5× (53) |  |
| anvil-brep 0.2.0 | 21× (30) | 77× (30) | 12× (9) | 1.0× (30) |  |
| SMLib (smlib-rs) | 23× (40) | 107× (40) | 12× (32) | 8.6× (40) |  |
| remus 2026.2.2 | 20× (40) | 27× (40) | 13× (30) | 3.9× (40) | 3.8× (40) |
| keel 0.1 (f8b68bb) | 50× (21) | 123× (21) |  |  |  |
| brepkit 4.12.12 | 29× (82) | 73× (82) | 7.2× (50) | 1.5× (69) |  |
| vcad-kernel 0.10.0 | 9.7× (25) | 9.7× (25) | 55× (11) | 2.7× (25) | 1.1× (25) |
| truck (32d7780) | 12× (7) | 21× (7) |  | 1.2× (7) |  |
| monstertruck 0.4.3 | 4.5× (12) | 4.9× (12) | 110× (3) | 2.6× (12) | 1.0× (12) |
| CGAL 6.2.1 corefinement | 56× (28) | 176× (28) | 129× (14) | 2.6× (28) | 0.5× (27) |
| CGAL 6.2.1 Nef polyhedra | 50× (35) | 198× (35) | 16× (32) | 26× (35) | 12× (31) |
| geogram 1.10.2 | 46× (35) | 184× (35) | 71× (19) | 2.9× (35) | 1.4× (29) |
| Cherchi et al. (7bd6c26) | 26× (28) | 34× (28) | 4,792× (24) | 0.2× (28) | 0.1× (24) |
| libigl 2.6.3 | 327× (31) | 401× (31) | 286× (18) | 0.3× (31) | 0.1× (24) |
| SISL 4.7 (3eab298) | 111× (2) | 306× (2) |  |  |  |
| GoTools 5.0 (084589a) | 902× (2) | 1,252× (2) |  |  |  |
| SolveSpace (1afc496) | 50× (31) | 48× (31) | 12× (11) | 19× (31) | 9.0× (29) |

## How many cases each kernel gets right

Any way of running it counts. `invalid` are right volumes that the kernel's own check turns down.

| Kernel | Licence | Right | Wrong | Failed | Too slow | No function | Invalid |
|---|---|---:|---:|---:|---:|---:|---:|
| Heartwood | MIT OR Apache-2.0 | 114 | 0 | 2 | 0 | 10 | 2 |
| OpenCASCADE 8.0.1 | LGPL-2.1 with exception | 116 | 1 | 0 | 4 | 0 | 1 |
| Manifold 4.0.0 | Apache-2.0 | 74 | 0 | 0 | 5 | 47 | 0 |
| springrep 2.6.1 | MIT OR Apache-2.0 | 91 | 0 | 0 | 18 | 15 | 0 |
| next.BREP 0.40.0 | Autodrop3d's own, which asks for all changes back | 71 | 1 | 0 | 0 | 26 | 0 |
| SolidCraft 0.69.1 (solidcore) | Apache-2.0 | 59 | 0 | 0 | 9 | 32 | 2 |
| arris 0.15.0 | MIT OR Apache-2.0 | 60 | 0 | 4 | 16 | 18 | 0 |
| cad-kernel 0.42.1 | MIT OR Apache-2.0 | 59 | 0 | 3 | 0 | 36 | 2 |
| anvil-brep 0.2.0 | MIT OR Apache-2.0 | 34 | 1 | 5 | 5 | 53 | 0 |
| SMLib (smlib-rs) | Apache-2.0 | 47 | 5 | 0 | 3 | 43 | 3 |
| remus 2026.2.2 | Apache-2.0 | 46 | 2 | 11 | 0 | 39 | 1 |
| keel 0.1 (f8b68bb) | GPL-3.0-or-later | 21 | 1 | 15 | 5 | 44 | 0 |
| brepkit 4.12.12 | AGPL-3.0 | 92 | 25 | 1 | 7 | 1 | 6 |
| vcad-kernel 0.10.0 | MIT | 27 | 7 | 0 | 13 | 51 | 5 |
| truck (32d7780) | Apache-2.0 | 7 | 0 | 31 | 1 | 59 | 0 |
| monstertruck 0.4.3 | Apache-2.0 | 12 | 0 | 23 | 4 | 59 | 3 |
| CGAL 6.2.1 corefinement | GPL-3.0-or-later | 28 | 0 | 2 | 7 | 61 | 0 |
| CGAL 6.2.1 Nef polyhedra | GPL-3.0-or-later | 35 | 0 | 0 | 17 | 46 | 0 |
| geogram 1.10.2 | BSD-3-Clause | 35 | 0 | 0 | 6 | 57 | 0 |
| Cherchi et al. (7bd6c26) | MIT | 28 | 3 | 2 | 8 | 57 | 0 |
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
- keel 0.1 (f8b68bb): C8/torus*cylinder (8e-01)
- brepkit 4.12.12: C10/cyl-cyl-inner-tangent (2e-03), C13/slab-slab (1e-04), C13/slab+slab (6e-05), C13/slab*slab (5e-02), C19/rods (5e-01), C19/rods/again (5e-01), C19/rings (3e+00), C19/rings/again (3e+00), C19/cone-ring (1e-01), C19/cone-ring/again (1e-01), C19/slab-ball (4e-01), C19/slab-ball/again (4e-01), C19/slab-ring (6e-01), C19/slab-ring/again (6e-01), C19/slab-slab (8e-01), C19/slab-slab/again (8e-01), C19/plate10-pin (8e-02), C19/plate10-pin/again (8e-02), C19/random (1e-01), C21/plate32 (6e-04), C25/field-field (2e-05), C28/crossing (1e-01), C28/roof (3e-01), C21/block-hole (9e-05), C21/torus (5e-04)
- vcad-kernel 0.10.0: C6/fuse (1e-02), C8/sphere-box (2e-02), C8/torus-box (1e+00), C8/torus*cylinder (1e-02), C10/tangent-hole (8e-02), C10/tangent-boss (5e-02), C10/cyl-cyl-inner-tangent (2e-01)
- Cherchi et al. (7bd6c26): C10/tangent-boss (5e-02), C3 (1e-01), C8/sphere+sphere (6e-01)

## What Heartwood gets wrong or cannot do

- C11/fillet-box12, C11/bracket-fillet1, C11/bracket-fillet2, C11/chamfer-box12, C12, C15/rounded-block, C15/bracket, C16/mass/bracket, C16/points/bracket, C16/rays/bracket: no function for it yet
- C26/grid7x4x4, C26/grid10: the result does not close along an edge
- C27/read/bracket-5, C27/cut/bracket-5: its own check says: edge 8 is 4.8e-6 off face 1

## The random pairs of C18

| Kernel | Wrong | Refused | Median ms | Slowest 1% from | Slowest |
|---|---:|---:|---:|---:|---:|
| Heartwood | 0 (0.0%) | 0 (0.0%) | 0.124 | 0.821 | 8.983 |
| OpenCASCADE 8.0.1 | 3 (0.6%) | 0 (0.0%) | 13.664 | 214.422 | 512.450 |
| Manifold 4.0.0 | 0 (0.0%) | 1 (0.2%) | 8.132 | 308.079 | 770.364 |
| springrep 2.6.1 | 0 (0.0%) | 1 (0.2%) | 2.191 | 82.590 | 138.260 |
| SolidCraft 0.69.1 (solidcore) | 0 (0.0%) | 1 (1.0%) | 26.743 | 223.375 | 496.314 |
| brepkit 4.12.12 | 81 (16.2%) | 5 (1.0%) | 3.804 | 152.706 | 346.422 |

## Large cases on more threads

Time on the wall in ms, best way of running each kernel.

| Case | Kernel | 1 | 2 | 4 | all |
|---|---|---:|---:|---:|---:|
| C4/N32/seq | Heartwood | 679 | 174 | 164 | 233 |
| C4/N32/seq | Manifold 4.0.0 |  | 11,796 | 2,356 | 1,679 |
| C4/N32/multi | Heartwood | 70.5 | 46.3 | 20.7 | 19.6 |
| C4/N32/multi | OpenCASCADE 8.0.1 | 1,638 | 3,406 | 2,812 | 1,978 |
| C4/N32/multi | Manifold 4.0.0 | 7,248 | 9,428 | 4,669 | 2,254 |
| C5 | Heartwood | 0.76 | 0.66 | 0.43 | 0.63 |
| C5 | OpenCASCADE 8.0.1 | 221 | 440 | 1,165 | 346 |
| C5 | Manifold 4.0.0 | 692 | 879 | 621 | 233 |
| C9/L3/seq | Heartwood | 1,643 | 612 | 350 | 343 |
| C9/L3/seq | Manifold 4.0.0 | 2,461 | 1,275 | 690 | 140 |
| C9/L3/multi | Heartwood | 1,318 | 249 | 176 | 101 |
| C9/L3/multi | OpenCASCADE 8.0.1 | 20,129 | 35,566 | 17,339 | 15,306 |
| C9/L3/multi | Manifold 4.0.0 | 354 | 697 | 735 | 217 |
| C15/plate32 | Heartwood | 7.39 | 8.13 | 3.10 | 3.83 |
| C15/plate32 | OpenCASCADE 8.0.1 | 27,409 | 27,982 | 15,673 | 8,760 |
| C16/mass/plate32 | Heartwood | 0.20 | 0.22 | 0.16 | 0.14 |
| C16/mass/plate32 | OpenCASCADE 8.0.1 | 88.6 | 152 | 88.9 | 77.5 |
| C16/mass/plate32 | Manifold 4.0.0 |  |  | 3.87 | 2.68 |
| C16/points/plate10 | Heartwood | 7.49 | 6.83 | 2.72 | 1.75 |
| C16/points/plate10 | OpenCASCADE 8.0.1 | 51,557 |  | 43,509 | 34,544 |
| C16/points/plate10 | Manifold 4.0.0 | 193 | 146 | 46.0 | 25.9 |
| C16/rays/plate10 | Heartwood | 100 | 35.4 | 11.3 | 6.22 |
| C16/rays/plate10 | OpenCASCADE 8.0.1 | 31,944 | 33,593 | 33,193 | 14,188 |
| C16/rays/plate10 | Manifold 4.0.0 | 2,911 | 1,682 | 1,384 | 2,107 |
| C16/points/ring | Heartwood | 14.3 | 13.6 | 4.37 | 2.79 |
| C16/points/ring | OpenCASCADE 8.0.1 | 3,200 | 4,399 | 4,615 | 3,199 |
| C16/points/ring | Manifold 4.0.0 | 79.5 | 43.7 | 23.1 | 12.6 |
| C16/rays/ring | Heartwood | 1,368 | 205 | 87.7 | 28.0 |
| C16/rays/ring | OpenCASCADE 8.0.1 | 742 | 1,325 | 1,140 | 861 |
| C16/rays/ring | Manifold 4.0.0 | 1,457 | 626 | 680 | 1,257 |
| C16/points/bracket | OpenCASCADE 8.0.1 | 8,340 | 21,166 | 9,640 | 8,325 |
| C16/rays/bracket | OpenCASCADE 8.0.1 | 1,795 | 7,839 | 1,926 | 2,142 |
| C17/export | Heartwood | 4.83 | 4.81 | 3.51 | 3.15 |
| C17/export | OpenCASCADE 8.0.1 | 1,647 | 5,665 | 1,434 | 2,297 |
| C17/import | Heartwood | 26.1 | 17.5 | 19.8 | 21.2 |
| C17/import | OpenCASCADE 8.0.1 | 3,736 |  | 7,681 | 5,731 |
| C19/plate10-plate10 | Heartwood | 1.60 | 1.19 | 1.17 | 1.20 |
| C19/plate10-plate10 | OpenCASCADE 8.0.1 | 917 | 3,811 | 4,074 | 1,877 |
| C19/random | Heartwood | 4.35 | 2.84 | 4.06 | 2.96 |
| C20/assembly1000 | Heartwood | 5.56 | 3.22 | 2.14 | 1.70 |
| C20/assembly1000 | OpenCASCADE 8.0.1 | 748 | 1,256 | 2,633 | 899 |
| C21/plate32 | Heartwood | 8.04 | 6.81 | 5.35 | 5.88 |
| C21/plate32-across | Heartwood | 2.93 | 2.67 | 2.29 | 2.92 |
| C22/plate32 | Heartwood | 18.8 | 11.0 | 11.5 | 12.2 |
| C22/plate32 | OpenCASCADE 8.0.1 | 832 |  | 2,079 | 948 |
| C22/plate32 | Manifold 4.0.0 |  | 6,134 | 5,694 | 3,577 |
| C22/plate32-across | Heartwood | 7.75 | 4.50 | 5.67 | 4.70 |
| C22/plate32-across | OpenCASCADE 8.0.1 | 730 |  | 5,397 | 623 |
| C22/plate32-across | Manifold 4.0.0 |  | 2,298 | 580 | 986 |
| C23/H200/build | Heartwood | 15.0 | 9.04 | 9.08 | 12.8 |
| C23/H200/build | OpenCASCADE 8.0.1 | 12,374 |  | 22,827 | 8,693 |
| C23/H200/build | Manifold 4.0.0 |  | 13,791 | 6,146 | 2,925 |
| C23/H200/change | Heartwood | 14.7 | 13.2 | 13.0 | 14.0 |
| C23/H200/change | OpenCASCADE 8.0.1 | 6,237 |  | 15,501 | 6,529 |
| C23/H200/change | Manifold 4.0.0 | 27,348 | 6,756 | 12,165 | 3,613 |
| C24/place | Heartwood | 0.064 | 0.058 | 0.064 | 0.064 |
| C24/place | OpenCASCADE 8.0.1 | 1.44 | 2.14 | 2.15 | 1.18 |
| C24/place | Manifold 4.0.0 | 5.17 | 2.81 | 4.85 | 3.20 |
| C24/mass | Heartwood | 0.046 | 0.034 | 0.041 | 0.040 |
| C24/mass | OpenCASCADE 8.0.1 | 2,326 | 5,314 | 4,668 | 2.40 |
| C24/mass | Manifold 4.0.0 | 2,024 | 674 | 734 | 730 |
| C26/grid10 | OpenCASCADE 8.0.1 | 5,302 | 20,779 | 10,876 | 5,264 |
| C26/grid10 | Manifold 4.0.0 | 950 | 144 | 111 | 53.8 |
| C26/wall20 | Heartwood | 166 | 48.9 | 29.8 | 28.0 |
| C26/wall20 | OpenCASCADE 8.0.1 | 1,243 | 6,512 | 3,108 | 1,066 |
| C26/wall20 | Manifold 4.0.0 | 161 | 45.9 | 48.0 | 26.0 |

## Processor time on one thread, least of the runs

The first column is Heartwood in ms. The others are factors, with ms in brackets.

| Case | Heartwood | OpenCASCADE 8.0.1 | Manifold 4.0.0 | springrep 2.6.1 | next.BREP 0.40.0 | SolidCraft 0.69.1 (solidcore) | arris 0.15.0 | cad-kernel 0.42.1 | anvil-brep 0.2.0 | SMLib (smlib-rs) | remus 2026.2.2 | keel 0.1 (f8b68bb) | brepkit 4.12.12 | vcad-kernel 0.10.0 | truck (32d7780) | monstertruck 0.4.3 | CGAL 6.2.1 corefinement | CGAL 6.2.1 Nef polyhedra | geogram 1.10.2 | Cherchi et al. (7bd6c26) | libigl 2.6.3 | SISL 4.7 (3eab298) | GoTools 5.0 (084589a) | SolveSpace (1afc496) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| C1 | 0.042 | 40× (1.66) | 41× (1.74), off by 2e-05 | 9.9× (0.42) | 5.1× (0.21) | 160× (6.71) | 612× (25.7) | 24× (1.01) | 96× (4.01) | 91× (3.80) | **0.9×** (0.038) | 83× (3.50) | 30× (1.24) | 782× (32.8) | failed | 2,306× (96.8) | 808× (33.9), off by 2e-05 | 316× (13.3), off by 2e-05 | 4,392× (184), off by 2e-05 | 4,980× (209), off by 2e-05 | 4,439× (186), off by 2e-05 | - | - | 242× (10.1) |
| C2 | 0.10 | 28× (2.82) | **1.2×** (0.12) | 8.5× (0.86) | 8.9× (0.89) | 38× (3.85) | 5.7× (0.57) | 10× (1.04) | 4.1× (0.41) | 9.4× (0.95) | 19× (1.96) | 11× (1.15) | 23× (2.34) | 7.7× (0.78) | 4.1× (0.41) | 4.4× (0.45) | 1.6× (0.16) | 5.0× (0.50) | 15× (1.50) | 5.0× (0.51) | 23× (2.33) | - | - | 1.8× (0.19) |
| C3 | 0.093 | 14× (1.29) | **1.1×** (0.10) | 7.2× (0.67) | 8.8× (0.82) | 47× (4.36) | 5.7× (0.53) | 11× (1.02) | 2.2× (0.20) | 13× (1.23) | 13× (1.24) | 57× (5.28) | 19× (1.76) | 7.3× (0.68) | failed | failed | 2.7× (0.25) | 24× (2.21) | 18× (1.63) | wrong | 38× (3.48) | - | - | 2.0× (0.19) |
| C4/N4/seq | 0.57 | 112× (63.4) | 112× (63.4), off by 2e-04 | 43× (24.6) | 11× (6.24) | 1,426× (808) | over 20 s | 93× (52.9) | 226× (128) | 124× (70.0) | 2.9× (1.67) | 1,024× (580) | 94× (53.5) | 1,917× (1,086) | over 20 s | over 20 s | 3,743× (2,121), off by 2e-04 | over 30 s | over 20 s | over 20 s | over 20 s | - | - | 790× (448) |
| C4/N4/multi | 0.42 | 71× (29.8) | 82× (34.2), off by 2e-04 | 8.9× (3.74) | 16× (6.56) | 202× (84.7) | 598× (251) | 1,478× (620) | - | 279× (117) | 56× (23.7) | 1,245× (522) | 21× (8.62) | - | - | - | - | 13,622× (5,710), off by 2e-04 | 10,430× (4,372), off by 2e-04 | over 20 s | - | - | - | - |
| C4/N10/seq | 5.56 | 285× (1,584) | 84× (465), off by 2e-04 | 105× (584) | 37× (208) | over 20 s | over 20 s | 185× (1,027) | over 20 s | 148× (826) | 9.5× (52.6) | over 20 s | 205× (1,141) | over 20 s | failed | failed | over 30 s | over 30 s | over 20 s | over 20 s | over 20 s | - | - | over 20 s |
| C4/N10/multi | 3.19 | 44× (141) | 75× (239), off by 2e-04 | 14× (44.6) | 24× (77.7) | 194× (618) | over 20 s | 1,134× (3,614) | - | 351× (1,119) | 155× (495) | over 20 s | 11× (33.5) | - | - | - | - | over 30 s | - | - | - | - | - | - |
| C4/N32/seq | 223 | over 60 s | over 30 s | over 25 s |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C4/N32/multi | 36.0 | 46× (1,657) | 118× (4,237), off by 2e-04 | over 25 s |  |  |  |  |  |  |  |  | 20× (729) |  |  |  |  |  |  |  |  |  |  |  |
| C5 | 0.76 | 293× (224) | 693× (529), off by 2e-04 | over 25 s |  |  |  |  |  |  |  |  | 416× (317) |  |  |  |  |  |  |  |  |  |  |  |
| C6/common | 0.12 | 48× (5.83) | 36× (4.35), off by 6e-04 | 16× (1.94) | 78× (9.54) | 136× (16.6) | 1,506× (183) | 7.9× (0.97) | 56× (6.83) | 173× (21.1) | 64× (7.74) | failed | 44× (5.36) | 1.5× (0.18) | failed | failed | 1,526× (186), off by 6e-04 | 948× (115), off by 6e-04 | 3,392× (413), off by 6e-04 | 5,852× (713), off by 6e-04 | 6,481× (789), off by 6e-04 | - | - | 126× (15.4) |
| C6/fuse | 0.12 | 49× (6.09) | 45× (5.49), off by 4e-04 | 17× (2.10) | 82× (10.1) | 133× (16.4) | 1,489× (183) | 8.2× (1.01) | 55× (6.80) | 183× (22.6) | 64× (7.87) | failed | 47× (5.80) | wrong | failed | failed | 1,435× (177), off by 4e-04 | 1,190× (146), off by 4e-04 | 4,212× (518), off by 4e-04 | 10,074× (1,239), off by 4e-04 | 6,331× (779), off by 4e-04 | - | - | 124× (15.3) |
| C7 | 0.25 | 99× (24.8) | 19× (4.68), off by 4e-04 | 114× (28.7) | 9.0× (2.28) | 124× (31.2) | 619× (156) | 9.1× (2.29) | 155× (39.2) | 114× (28.7) | 35× (8.75) | failed | 37× (9.29) | 215× (54.2) | failed | 756× (191) | 166× (41.7), off by 4e-04 | 241× (60.8), off by 4e-04 | 1,693× (427), off by 4e-04 | 3,906× (985), off by 4e-04 | 1,988× (501), off by 4e-04 | - | - | 50× (12.6) |
| C8/sphere-box | 0.073 | 32× (2.31) | 82× (5.99), off by 1e-03 | 6.4× (0.46) | 23× (1.66) | 447× (32.7) | 71× (5.16) | 7.1× (0.52) | 23× (1.68) | 24× (1.73) | 61× (4.48) | failed | 32× (2.37) | wrong | failed | failed | 696× (50.8), off by 1e-03 | 8,870× (648), off by 1e-03 | 4,676× (342), off by 1e-03 | 1,194× (87.2), off by 1e-03 | 11,797× (862), off by 1e-03 | - | - | 323× (23.6) |
| C8/sphere+sphere | 0.063 | 119× (7.52) | 212× (13.4), off by 1e-03 | 5.2× (0.33) | 4.5× (0.28) | 1,075× (67.7) | 1,206× (75.9) | 7.2× (0.45) | 39× (2.43) | over 20 s | 171× (10.7) | failed | 57× (3.57) | 54× (3.42) | failed | failed | 1,724× (109), off by 9e-04 | over 30 s | 11,015× (693), off by 9e-04 | wrong | 30,131× (1,896), off by 9e-04 | - | - | 665× (41.8) |
| C8/cone-cylinder | 0.23 | 144× (33.2) | 19× (4.29), off by 4e-04 | 133× (30.6) | 8.9× (2.05) | 123× (28.4) | 569× (131) | 14× (3.12) | 87× (20.1) | 103× (23.8) | 131× (30.3) | - | 39× (9.11) | 107× (24.8) | failed | 2,685× (619) | 194× (44.7), off by 4e-04 | 296× (68.2), off by 4e-04 | 2,004× (462), off by 4e-04 | 4,773× (1,101), off by 4e-04 | 2,386× (550), off by 4e-04 | - | - | 74× (17.1) |
| C8/torus-box | 0.051 | 35× (1.81) | 402× (20.5), off by 8e-04 | 10× (0.52) | 31× (1.60) | 1,640× (83.8) | 133× (6.79) | 11× (0.54) | 82× (4.18) | over 20 s | 51× (2.63) | failed | 42× (2.17) | wrong | failed | failed | 1,860× (95.0), off by 8e-04 | 29,314× (1,497), off by 8e-04 | 12,891× (659), off by 8e-04 | 7,055× (360), off by 8e-04 | 42,200× (2,156), off by 8e-04 | - | - | 470× (24.0) |
| C8/torus*cylinder | 0.43 | 70× (29.8) | 19× (8.17), off by 6e-04 | 81× (34.8) | 6.0× (2.55) | 139× (59.3) | 377× (161) | 11× (4.72) | 208× (88.9) | 60× (25.6) | 73× (31.1) | wrong | 11× (4.82) | wrong | failed | failed | 157× (67.1), off by 6e-04 | 1,117× (478), off by 6e-04 | 1,501× (642), off by 6e-04 | 1,122× (480), off by 6e-04 | 3,673× (1,571), off by 6e-04 | - | - | 79× (34.0) |
| C9/L1/seq | 0.59 | 24× (14.1) | **1.2×** (0.73) | 9.3× (5.44) | 16× (9.46) | 50× (29.3) | 6.6× (3.90) | 7.8× (4.59) | 5.1× (2.98) | 18× (10.5) | 20× (11.6) | 133× (78.1) | 22× (13.0) | 33× (19.4) | failed | failed | over 30 s | 30× (17.8) | 30× (17.7) | failed | 113× (66.4) | - | - | 3.6× (2.09) |
| C9/L1/multi | 0.59 | 20× (11.7) | **1.2×** (0.73) | 9.1× (5.40) | 15× (8.84) | 26× (15.5) | 4.7× (2.75) | 31× (18.4) | - | 18× (10.7) | 19× (11.1) | 129× (76.6) | 19× (11.3) | - | - | - | - | 31× (18.1) | 21× (12.1) | 27× (16.1) | - | - | - | - |
| C9/L2/seq | 14.0 | 32× (449) | 1.7× (23.1) | 24× (335) | 72× (1,008) | 320× (4,477) | 22× (311) | 17× (232) | 19× (271) | 30× (413) | 36× (504) | failed | 47× (655) | 50× (694) | failed | failed | over 30 s | 50× (699) | 135× (1,888) | failed | 327× (4,572) | - | - | 11× (148) |
| C9/L2/multi | 10.3 | 20× (209) | **1.4×** (14.1) | 16× (160) | 56× (579) | 35× (358) | 21× (216) | 61× (630) | - | wrong | 16× (168) | failed | 30× (311) | - | - | - | - | 42× (434) | 46× (479) | 51× (524) | - | - | - | - |
| C9/L3/seq | 395 | over 60 s | 1.6× (640) | over 25 s |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C9/L3/multi | 238 | 74× (17,622) | 1.5× (358) | 75× (17,975) |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C10/tangent-hole | 0.067 | 41× (2.71) | 25× (1.65), off by 1e-04 | 15× (1.02) | 28× (1.88) | 253× (16.9) | failed | 16× (1.04) | - | 46× (3.09) | failed | failed | 44× (2.92) | wrong | failed | failed | failed | 305× (20.4), off by 7e-05 | 4,875× (326), off by 1e-04 | 3,356× (225), off by 1e-04 | 2,467× (165), off by 1e-04 | - | - | 51× (3.41) |
| C10/tangent-boss | 0.057 | 28× (1.59) | 19× (1.05), off by 7e-05 | 7.8× (0.44) | 24× (1.37) | 206× (11.6) | 223× (12.6) | 11× (0.64) | 41× (2.33) | 22× (1.24) | 28× (1.57) | failed | 41× (2.29) | wrong | failed | failed | 133× (7.51), off by 7e-05 | 2,547× (144), off by 7e-05 | 5,391× (305), off by 7e-05 | wrong | 3,182× (180), off by 7e-05 | - | - | 57× (3.23) |
| C10/cyl+cyl-tangent | 0.073 | 56× (4.08) | 15× (1.07), off by 4e-04 | 13× (0.95) | 11× (0.84) | 287× (21.0) | 410× (30.1) | 18× (1.31) | 50× (3.65) | 54× (3.93) | 15× (1.08) | failed | 61× (4.51) | 419× (30.7) | failed | failed | 13× (0.95), off by 4e-04 | 505× (37.1), off by 4e-04 | 6,922× (508), off by 4e-04 | 6,998× (513), off by 4e-04 | 1,200× (88.0), off by 4e-04 | - | - | 71× (5.22) |
| C10/cyl-cyl-inner-tangent | 0.069 | 37× (2.53) | 34× (2.34), off by 4e-04 | 12× (0.79) | 445× (30.5) | 283× (19.4) | failed | 24× (1.62) | - | 36× (2.44) | failed | failed | wrong | wrong | failed | failed | failed | 584× (40.1), off by 9e-03 | 6,797× (467), off by 4e-04 | 13,791× (947), off by 4e-04 | 10,877× (747), off by 4e-04 | - | - | failed |
| C10/coincident-wall | 0.049 | 50× (2.47) | 176× (8.68), off by 1e-04 | 36× (1.79) | 107× (5.28) | 653× (32.2) | 423× (20.8) | 28× (1.36) | 188× (9.24) | 120× (5.93) | 39× (1.93) | 177× (8.71) | 304× (15.0) | 982× (48.4) | failed | failed | 1,334× (65.7), off by 1e-04 | 5,943× (293), off by 1e-04 | 7,579× (373), off by 1e-04 | 47,198× (2,324), off by 1e-04 | 27,892× (1,374), off by 1e-04 | - | - | 213× (10.5) |
| C10/same-hole-again | 0.032 | 47× (1.50) | 118× (3.78), off by 1e-04 | 49× (1.58) | 41× (1.33) | 747× (24.0) | 547× (17.5) | 43× (1.40) | 253× (8.12) | 100× (3.22) | 135× (4.34) | 191× (6.13) | 481× (15.4) | 1,014× (32.5) | failed | failed | 2,414× (77.4), off by 1e-04 | 9,819× (315), off by 1e-04 | 12,037× (386), off by 1e-04 | over 20 s | 27,595× (885), off by 1e-04 | - | - | failed |
| C11/fillet-box12 | no function | 5.79 | - | 3.44 | 7.78 | 85.4 | 1.48 | 0.36 | wrong | 23.4 | 27.5 | - | 2.05 | 2.79 | - | - | - | - | - | - | - | - | - | - |
| C11/bracket-fillet1 | no function | 6.18 | - | 0.82 | 4.04 | 55.1 | 1.74 | 5.53 | 3.28 | 4.22 | 1.60 | - | 1.10 | - | - | - | - | - | - | - | - | - | - | - |
| C11/bracket-fillet2 | no function | 11.6 | - | 2.32 | 12.2 | 54.9 | 12.3 | failed | failed | 17.0 | wrong | - | 3.07 | - | - | - | - | - | - | - | - | - | - | - |
| C11/chamfer-box12 | no function | 5.47 | - | 37.1 | wrong | 37.3 | 1.08 | - | 59.4 | 15.0 | 1.21 | - | failed | 0.079 | - | - | - | - | - | - | - | - | - | - |
| C12 | no function | 3.85 | - | 0.31 | 7.45 | 10.3 | 0.76 | 16.0 | 0.29 | 7.49 | 0.20 | - | 0.070 | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab-box | 1.01 | 50× (50.9) | - | - | - | - | - | - | - | - | - | - | 40× (40.5) | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab-slab | 4.08 | 32× (129) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab+slab | 3.91 | 34× (133) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab*slab | 4.22 | 31× (132) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C14/gap/1e-9 | 0.085 | 16× (1.34) | 1.5× (0.13), off by 5e-11 | 11× (0.95) | 15× (1.30) | 45× (3.83) | 5.2× (0.44) | 8.3× (0.70) | 2.5× (0.21) | 5.7× (0.48) | 11× (0.94) | 9.8× (0.83) | 16× (1.37) | 10× (0.85) | 11× (0.92) | 3.9× (0.33) | **0.9×** (0.080) | 18× (1.49) | 5.3× (0.44) | **0.8×** (0.070) | 25× (2.10) | - | - | 2.1× (0.18) |
| C14/overlap/1e-9 | 0.089 | 17× (1.54) | **1.2×** (0.11), off by 2e-11 | 11× (0.97) | 14× (1.22) | 43× (3.81) | 5.3× (0.47) | 9.7× (0.86) | 2.2× (0.20) | 5.1× (0.45) | 7.3× (0.65) | 6.6× (0.58) | 15× (1.37) | 9.6× (0.85) | failed | 4.4× (0.39) | 60× (5.36) | 31× (2.75) | 46× (4.03) | 15× (1.34) | 284× (25.1) | - | - | 2.1× (0.19) |
| C14/step/1e-9 | 0.17 | 20× (3.24) | **0.8×** (0.13), off by 2e-11 | 12× (2.00) | 16× (2.71) | 44× (7.26) | 5.6× (0.92) | 8.8× (1.46) | 2.8× (0.47) | 7.7× (1.28) | 9.4× (1.55) | 118× (19.5) | 15× (2.45) | 6.0× (0.99) | failed | over 20 s | 35× (5.86) | 46× (7.65) | 27× (4.54) | 14× (2.29) | 243× (40.1) | - | - | 2.1× (0.35) |
| C14/gap/1e-7 | 0.086 | 16× (1.40) | **1.2×** (0.11), off by 5e-09 | 16× (1.37) | 9.9× (0.86) | 44× (3.84) | failed | 12× (1.02) | 2.4× (0.20) | 6.3× (0.54) | 8.3× (0.71) | 4.5× (0.39) | 15× (1.27) | 15× (1.26) | 12× (1.00) | 3.8× (0.33) | **0.9×** (0.079) | 17× (1.43) | 6.1× (0.53) | **0.8×** (0.071) | 30× (2.57) | - | - | 2.0× (0.18) |
| C14/overlap/1e-7 | 0.087 | 18× (1.58) | **1.2×** (0.11), off by 2e-09 | 18× (1.54) | 9.2× (0.80) | 44× (3.81) | 5.8× (0.50) | 8.5× (0.74) | 2.5× (0.22) | 6.0× (0.53) | 7.1× (0.62) | 7.5× (0.66) | 17× (1.44) | 9.7× (0.85) | failed | 4.5× (0.40) | 52× (4.57) | 22× (1.90) | 34× (2.98) | 16× (1.36) | 309× (27.0) | - | - | 2.2× (0.19) |
| C14/step/1e-7 | 0.26 | 13× (3.49) | **0.5×** (0.13), off by 2e-09 | 10× (2.70) | 7.0× (1.86) | 27× (7.21) | failed | 5.7× (1.50) | 1.7× (0.45) | 5.1× (1.36) | failed | 50× (13.3) | 10× (2.73) | 4.8× (1.28) | failed | over 20 s | 24× (6.33) | 39× (10.4) | 14× (3.72) | 12× (3.06) | 167× (44.0) | - | - | **1.4×** (0.37) |
| C14/gap/1e-5 | 0.064 | 9.5× (0.61) | **1.1×** (0.073) | 11× (0.68) | 10× (0.64) | 60× (3.82) | 12× (0.80) | 15× (0.93) | failed | 5.0× (0.32) | 10× (0.66) | 4.7× (0.30) | 19× (1.19) | 7.6× (0.49) | 14× (0.92) | 5.2× (0.33) | **1.2×** (0.079) | 23× (1.48) | 6.9× (0.44) | **1.1×** (0.071) | 35× (2.25) | - | - | 2.3× (0.15) |
| C14/overlap/1e-5 | 0.11 | 38× (4.01) | **1.0×** (0.11) | 9.2× (0.99) | 8.7× (0.93) | 36× (3.79) | 5.2× (0.56) | 11× (1.22) | 1.9× (0.20) | 3.3× (0.35) | 8.3× (0.89) | 5.0× (0.53) | 15× (1.59) | 8.8× (0.94) | 17× (1.78) | 4.2× (0.45) | 31× (3.31) | 32× (3.41) | 25× (2.70) | 11× (1.16) | 260× (27.8) | - | - | 2.2× (0.24) |
| C14/step/1e-5 | 0.16 | 21× (3.38) | **1.4×** (0.22) | 9.0× (1.41) | 12× (1.91) | 76× (12.0) | 5.4× (0.86) | 9.4× (1.48) | failed | 7.3× (1.15) | 16× (2.60) | 49× (7.72) | 28× (4.38) | 6.5× (1.03) | failed | over 20 s | 44× (6.98) | 65× (10.3) | 34× (5.39) | 19× (2.95) | 189× (29.8) | - | - | failed |
| C14/gap/1e-3 | 0.072 | 11× (0.79) | **1.4×** (0.099) | 9.0× (0.65) | 9.0× (0.65) | 51× (3.68) | 12× (0.83) | 13× (0.94) | 2.3× (0.16) | 4.4× (0.32) | 9.1× (0.65) | 3.6× (0.26) | 16× (1.16) | 6.8× (0.49) | 9.4× (0.68) | 4.6× (0.33) | **1.1×** (0.079) | 20× (1.42) | 7.1× (0.51) | **1.0×** (0.072) | 29× (2.08) | - | - | 2.0× (0.14) |
| C14/overlap/1e-3 | 0.12 | 29× (3.36) | **1.0×** (0.11) | 8.3× (0.97) | 7.8× (0.92) | 54× (6.30) | 4.8× (0.56) | 9.4× (1.11) | 3.0× (0.36) | 3.6× (0.43) | 6.5× (0.76) | 6.5× (0.76) | 15× (1.73) | 8.7× (1.02) | 19× (2.29) | 3.8× (0.45) | 35× (4.08) | 29× (3.38) | 32× (3.81) | 11× (1.29) | 151× (17.8) | - | - | 2.1× (0.24) |
| C14/step/1e-3 | 0.16 | 21× (3.27) | **1.0×** (0.17) | 7.3× (1.15) | 9.3× (1.47) | 64× (10.1) | 5.6× (0.89) | 9.2× (1.45) | 3.0× (0.48) | 7.0× (1.10) | 9.8× (1.55) | 77× (12.2) | 20× (3.10) | 6.9× (1.09) | failed | failed | 36× (5.73) | 67× (10.5) | 34× (5.34) | 24× (3.81) | 205× (32.3) | - | - | 2.4× (0.37) |
| C15/plate32 | 6.70 | 3,065× (20,538) | - | over 25 s |  |  |  |  |  |  |  |  | 89× (598) |  |  |  |  |  |  |  |  |  |  |  |
| C15/ball | 0.81 | 54× (43.9) | - | 34× (27.3) | 7.4× (6.02) | 1,813× (1,466) | 27× (21.6) | 37× (29.6) | 16× (12.6) | wrong | 26× (21.3) | failed | 52× (42.0) | - | failed | failed | - | - | - | - | - | - | - | - |
| C15/ring | 0.70 | 83× (58.3) | - | 33× (23.0) | 15× (10.5) | 743× (523) | 29× (20.1) | 45× (31.7) | 52× (36.4) | wrong | 14× (10.0) | - | 35× (25.0) | - | failed | failed | - | over 10 s | - | - | - | - | - | - |
| C15/slab | 6.48 | 19× (124) | - | - | - | - | - | - | - | - | - | - | 28× (184) | - | - | - | - | - | - | - | - | - | - | - |
| C15/rounded-block | no function | 15.9 | - | 12.1 | 2.06 | 1,884 | 6.03 | 11.5 | 41.9 | wrong | 1.96 | - | 10.3 | - | - | - | - | - | - | - | - | - | - | - |
| C15/bracket | no function | 14.0 | - | 9.04 | 1.97 | 419 | 4.79 | failed | failed | wrong | 5.63 | - | 6.77 | - | - | - | - | - | - | - | - | - | - | - |
| C16/mass/plate32 | 0.19 | 446× (86.2) | over 30 s | over 25 s |  |  |  |  |  |  |  |  | 890× (172) |  |  |  |  |  |  |  |  |  |  |  |
| C16/mass/bracket | no function | 0.73 | - | 0.28 | 23.7 | 30.4 | 11.2 | failed | failed | 146 | wrong | - | 1.31 | - | - | - | - | - | - | - | - | - | - | - |
| C16/points/plate10 | 7.52 | 4,270× (32,103) | 13× (96.4) | over 25 s |  |  |  |  |  |  |  |  | 428× (3,217) |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/plate10 | 37.0 | 582× (21,494) | 39× (1,447) | over 25 s |  |  |  |  |  |  |  |  | 44× (1,627) |  |  |  |  |  |  |  |  |  |  |  |
| C16/points/ring | 14.5 | 187× (2,721) | 3.3× (48.1) | 49× (709) |  |  |  |  |  |  |  |  | 196× (2,844) |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/ring | 322 | 2.2× (709) | 2.2× (725) | 2.7× (882) |  |  |  |  |  |  |  |  | 4.7× (1,511) |  |  |  |  |  |  |  |  |  |  |  |
| C16/points/bracket | no function | 7,453 | - | 353 |  |  |  |  |  |  |  |  | 3,095 |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/bracket | no function | 1,696 | - | 647 |  |  |  |  |  |  |  |  | 2,138 |  |  |  |  |  |  |  |  |  |  |  |
| C17/export | 4.91 | 331× (1,624) | - | over 25 s |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C17/import | 18.7 | 188× (3,524) | - | over 25 s |  |  |  |  |  |  |  |  | 4.8× (89.3) |  |  |  |  |  |  |  |  |  |  |  |
| C19/boxes | 0.012 | 99× (1.16) | 2.7× (0.032), off by 4e-12 | 2.8× (0.033) | - | - | 51× (0.60) | - | - | - | - | - | 1.8× (0.021) | - | - | - | - | - | - | - | - | - | - | - |
| C19/boxes/again | 0.009 | 126× (1.15) | 3.4× (0.031), off by 4e-12 | 4.5× (0.040) | - | - | 50× (0.45) | - | - | - | - | - | 2.2× (0.020) | - | - | - | - | - | - | - | - | - | - | - |
| C19/rods | 0.010 | 370× (3.59) | 2,761× (26.8), off by 7e-07 | 583× (5.66) | - | - | 2,157× (20.9) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/rods/again | 0.009 | 412× (3.58) | 3,084× (26.8), off by 7e-07 | 233× (2.02) | - | - | 2,535× (22.0) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/rings | 0.014 | 436× (6.11) | over 30 s | 5,235× (73.3) | - | - | 2,309× (32.3) | - | - | - | - | - | wrong | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C19/rings/again | 0.013 | 479× (6.31) | over 30 s | 491× (6.47) | - | - | 2,185× (28.8) | - | - | - | - | - | wrong | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C19/cone-ring | 0.022 | 344× (7.46) | 92,622× (2,006), off by 9e-04 | 4,894× (106) | - | - | 2,188× (47.4) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/cone-ring/again | 0.018 | 433× (7.60) | 70,733× (1,243), off by 9e-04 | 4,364× (76.7) | - | - | 2,703× (47.5) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ball | 0.56 | 4.7× (2.62) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ball/again | 0.13 | 21× (2.62) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ring | 0.58 | 6.3× (3.65) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ring/again | 0.16 | 22× (3.62) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-slab | 5.68 | 6.5× (37.1) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-slab/again | 3.71 | 11× (39.9) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/plate10-pin | 0.041 | 232× (9.42) | 83,522× (3,396), off by 3e-04 | 2,400× (97.6) | - | - | over 20 s | - | - | - | - | over 20 s | wrong | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C19/plate10-pin/again | 0.027 | 279× (7.43) | 83,441× (2,225), off by 3e-04 | 441× (11.8) | - | - | over 20 s | - | - | - | - | over 20 s | wrong | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C19/plate10-plate10 | 1.62 | 569× (922) | over 30 s | 763× (1,238) |  |  |  |  |  |  |  |  | 14× (22.6) |  |  |  |  |  |  |  |  |  |  |  |
| C19/plate10-plate10/again | 1.80 | 626× (1,130) | over 30 s | over 20 s | - | - | over 20 s | - | - | - | - | over 20 s | 12× (22.3) | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C19/random | 4.42 | wrong | over 30 s | 1,715× (7,577) |  |  |  |  |  |  |  |  | wrong |  |  |  |  |  |  |  |  |  |  |  |
| C20/assembly1000 | 5.65 | 134× (756) | - | over 25 s |  |  |  |  |  |  |  |  | - |  |  |  |  |  |  |  |  |  |  |  |
| C21/block-hole | 0.058 | not checked | - | 15× (0.88) | 36× (2.09) | - | 1,173× (68.0) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C21/torus | 0.093 | not checked | - | 344× (32.0) | 63× (5.83) | - | 3,029× (282) | - | - | - | - | - | wrong | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C21/plate32 | 8.17 | over 60 s | - | over 25 s |  |  |  |  |  |  |  |  | wrong |  |  |  |  |  |  |  |  |  |  |  |
| C21/plate32-across | 2.98 | over 60 s | - | over 25 s |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C21/menger2 | 0.81 | not checked | - | 79× (63.9) | 114× (92.7) | - | 107× (87.5) | - | - | - | - | failed | **0.2×** (0.14) | - | - | - | - | - | - | - | - | - | - | - |
| C21/slab | 0.82 | not checked | - | - | - | - | - | - | - | - | - | - | 11× (9.29) | - | - | - | - | - | - | - | - | - | - | - |
| C22/block-hole | 0.13 | 27× (3.34) | 31× (3.90), off by 2e-05 | 13× (1.69) | 32× (4.04) | 344× (43.3) | 784× (98.8) | - | - | - | - | - | 29× (3.69) | - | - | - | - | - | - | - | - | - | - | - |
| C22/torus | 0.25 | 128× (31.8) | 429× (107), off by 8e-04 | 209× (51.9) | 37× (9.19) | 1,139× (283) | 1,515× (376) | - | - | - | - | - | 45× (11.2) | - | - | - | - | - | - | - | - | - | - | - |
| C22/plate32 | 18.6 | 45× (840) | over 30 s | over 25 s |  |  |  |  |  |  |  |  | 26× (480) |  |  |  |  |  |  |  |  |  |  |  |
| C22/plate32-across | 7.89 | 89× (706) | over 30 s | over 25 s |  |  |  |  |  |  |  |  | 59× (468) |  |  |  |  |  |  |  |  |  |  |  |
| C22/menger2 | 2.31 | 28× (64.6) | 2.5× (5.85) | 48× (110) | 76× (176) | 465× (1,072) | 43× (98.7) | - | - | - | - | failed | 23× (53.9) | - | - | - | - | - | - | - | - | - | - | - |
| C22/slab | 1.39 | 32× (44.7) | - | - | - | - | - | - | - | - | - | - | 50× (69.2) | - | - | - | - | - | - | - | - | - | - | - |
| C23/H50/build | 2.56 | 135× (347) | 454× (1,164), off by 7e-06 | 61× (156) | 92× (235) | over 20 s | over 20 s | 86× (220) | over 20 s | 63× (161) | 81× (208) | - | 91× (233) | over 20 s | failed | failed | over 30 s | over 30 s | over 20 s | over 20 s | over 20 s | - | - | 1,397× (3,583) |
| C23/H50/change | 2.37 | 163× (385) | 494× (1,171), off by 8e-06 | 58× (138) | 103× (245) | over 20 s | over 20 s | 91× (217) | over 20 s | 119× (282) | 90× (212) | - | 95× (224) | over 20 s | failed | failed | over 30 s | over 30 s | over 20 s | over 20 s | over 20 s | - | - | 1,696× (4,016) |
| C23/H100/build | 5.99 | 246× (1,471) | 650× (3,891), off by 1e-05 | 120× (721) | 161× (962) | over 20 s | over 20 s | 133× (795) | over 20 s | 152× (912) | 169× (1,012) | - | 158× (945) | over 20 s | failed | failed | over 30 s | over 10 s | over 20 s | over 20 s | over 20 s | - | - | over 20 s |
| C23/H100/change | 6.93 | 231× (1,602) | 562× (3,897), off by 1e-05 | 103× (713) | 147× (1,018) | over 20 s | over 20 s | 112× (775) | over 20 s | over 20 s | 110× (759) | - | 135× (934) | over 20 s | failed | failed | over 30 s | over 10 s | over 20 s | over 20 s | over 20 s | - | - | over 20 s |
| C23/H200/build | 15.2 | 380× (5,782) | over 30 s | over 25 s |  | over 20 s |  |  |  |  |  |  | 219× (3,339) |  |  |  |  |  |  |  |  |  |  |  |
| C23/H200/change | 14.9 | 389× (5,803) | 686× (10,222), off by 3e-05 | over 25 s |  | over 20 s |  |  |  |  |  |  | 226× (3,369) |  |  |  |  |  |  |  |  |  |  |  |
| C24/place | 0.056 | 25× (1.42) | 92× (5.19), off by 2e-04 | 2,112× (119) |  |  |  |  |  |  |  |  | 1,010× (56.8) |  |  |  |  |  |  |  |  |  |  |  |
| C24/mass | 0.036 | 59,120× (2,138) | 26,713× (966), off by 2e-04 | 92,829× (3,357) |  |  |  |  |  |  |  |  | 41,870× (1,514) |  |  |  |  |  |  |  |  |  |  |  |
| C25/field-box | 0.98 | 71× (69.5) | - | 97× (94.9) | 1.7× (1.67) | - | - | - | - | - | - | - | 24× (23.8) | - | - | - | - | - | - | - | - | - | - | - |
| C25/field-field | 6.61 | 21× (139) | - | 38× (249) | **0.8×** (5.00) | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C25/field+field | 6.62 | 21× (142) | - | 26× (174) | **0.8×** (5.04) | - | - | - | - | - | - | - | 13× (85.0) | - | - | - | - | - | - | - | - | - | - | - |
| C26/grid3 | 4.41 | 6.3× (27.7) | 2.3× (10.1) | 5.2× (23.1) | 29× (128) | 27× (119) | 164× (724) | 26× (115) | - | 12× (53.2) | - | - | 17× (74.0) | - | - | - | - | 25× (111) | 4.7× (20.9) | **1.0×** (4.43), off by 1e-02 | - | - | - | - |
| C26/grid7x4x4 | failed |  | 33.0 | 240 | 895 | 544 | over 20 s | 623 | - | 238 | - | - | 1,230 | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C26/grid6 | 38.2 | 12× (446) | 1.8× (70.4) | 13× (491) | 43× (1,635) | 31× (1,187) | over 20 s | 36× (1,359) | - | 11× (439) | - |  | 124× (4,724) | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C26/grid10 | failed | 2,088 | 361 |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C26/wall6 | 5.94 | 8.9× (53.1) | **1.5×** (8.76) | 7.6× (45.1) | 16× (95.8) | 29× (175) | 36× (211) | 20× (117) | - | 13× (77.4) | - |  | 16× (96.9) | - | - | - | - | 17× (101) | - | - | - | - | - | - |
| C26/wall20 | 74.3 | 9.9× (735) | 1.5× (115) |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C27/read/bracket-5 | 0.38 | 35× (13.5) | - | 35× (13.5) | 62× (23.6) | 1,349× (514) | 33× (12.5) | 14× (5.17) | - | - | failed |  | 2.0× (0.75) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/bracket-5 | 0.081 | 49× (4.01) | - | 217× (17.6) | 13× (1.04) | 6,421× (522) | 524× (42.6) | 22× (1.82) | - | - | failed |  | 18× (1.46) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/bracket-6 | 0.39 | 28× (11.1) | - | 29× (11.4) | 53× (20.6) | over 20 s | 32× (12.4) | 8.1× (3.16) | - | - | failed |  | 1.8× (0.70) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/bracket-6 | 0.076 | 48× (3.68) | - | 160× (12.1) | 13× (0.96) | over 20 s | 530× (40.3) | 23× (1.78) | - | - | failed |  | 19× (1.46) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/wavy-5 | 3.92 | 5.4× (21.0) | - | 13× (51.8) | 11× (43.3) | 18× (70.0) | over 20 s | 4.0× (15.8) | - | - | failed |  | **0.6×** (2.31) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/wavy-5 | 0.77 | 41× (31.1) | - | 99× (75.9) | 44× (33.5) | 115× (87.7) | over 20 s | 16× (11.9) | - | - | failed |  | 147× (113) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/wavy-6 | 4.09 | 6.4× (26.2) | - | 16× (67.2) | 34× (140) | 17× (69.1) | over 20 s | 2.5× (10.3) | - | - | failed |  | **0.5×** (1.95) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/wavy-6 | 0.74 | 32× (23.6) | - | 78× (57.7) | 42× (31.0) | 116× (85.4) | over 20 s | 12× (8.86) | - | - | failed |  | 123× (91.2) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C28/crossing | 0.74 | 44× (32.6) | - | - | - | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | 123× (91.2) | 794× (588) | - |
| C28/roof | 0.75 | 20× (15.3) | - | - | - | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | 98× (73.9) | 1,010× (760) | - |

## Time on the wall with as many threads as the kernel likes, least of the runs

The first column is Heartwood in ms. The others are factors, with ms in brackets.

| Case | Heartwood | OpenCASCADE 8.0.1 | Manifold 4.0.0 | springrep 2.6.1 | next.BREP 0.40.0 | SolidCraft 0.69.1 (solidcore) | arris 0.15.0 | cad-kernel 0.42.1 | anvil-brep 0.2.0 | SMLib (smlib-rs) | remus 2026.2.2 | keel 0.1 (f8b68bb) | brepkit 4.12.12 | vcad-kernel 0.10.0 | truck (32d7780) | monstertruck 0.4.3 | CGAL 6.2.1 corefinement | CGAL 6.2.1 Nef polyhedra | geogram 1.10.2 | Cherchi et al. (7bd6c26) | libigl 2.6.3 | SISL 4.7 (3eab298) | GoTools 5.0 (084589a) | SolveSpace (1afc496) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| C1 | 0.046 | 36× (1.65) | 34× (1.55), off by 2e-05 | 9.1× (0.42) | 4.7× (0.22) | 142× (6.53) | 1,112× (51.2) | 22× (1.02) | 263× (12.1) | 258× (11.9) | **0.9×** (0.043) | 123× (5.65) | 29× (1.33) | 1,391× (64.0) | failed | 8,357× (384) | 2,197× (101), off by 2e-05 | 777× (35.7), off by 2e-05 | 7,597× (349), off by 2e-05 | 15,111× (695), off by 2e-05 | 4,008× (184), off by 2e-05 | - | - | 218× (10.0) |
| C2 | 0.093 | 30× (2.80) | **1.4×** (0.13) | 9.1× (0.85) | 9.4× (0.88) | 40× (3.75) | 6.1× (0.57) | 11× (1.06) | 4.4× (0.41) | 10× (0.94) | 21× (1.93) | 12× (1.14) | 41× (3.77) | 8.2× (0.77) | 4.5× (0.42) | 4.9× (0.45) | 1.8× (0.17) | 5.5× (0.51) | 16× (1.48) | 5.5× (0.51) | 25× (2.32) | - | - | 2.1× (0.20) |
| C3 | 0.096 | 13× (1.28) | **1.2×** (0.11) | 6.9× (0.66) | 8.4× (0.81) | 44× (4.24) | 5.5× (0.53) | 11× (1.04) | 2.1× (0.20) | 13× (1.29) | 13× (1.22) | 93× (8.96) | 41× (3.92) | 7.0× (0.67) | failed | failed | 2.7× (0.26) | 44× (4.26) | 17× (1.63) | wrong | 36× (3.46) | - | - | 2.0× (0.20) |
| C4/N4/seq | 0.54 | 110× (59.2) | 44× (23.5), off by 2e-04 | 189× (101) | 12× (6.25) | 1,751× (939) | over 20 s | 224× (120) | 821× (440) | 449× (241) | 3.1× (1.65) | 2,118× (1,136) | 199× (107) | 4,159× (2,230) | over 20 s | over 20 s | 11,282× (6,050), off by 2e-04 | over 30 s | over 20 s | over 20 s | over 20 s | - | - | 825× (442) |
| C4/N4/multi | 0.41 | 29× (11.9) | 60× (24.6), off by 2e-04 | 38× (15.7) | 15× (6.38) | 217× (89.2) | 1,241× (511) | 2,873× (1,183) | - | 1,221× (503) | 57× (23.6) | 2,486× (1,023) | 40× (16.5) | - | - | - | - | 54,388× (22,386), off by 2e-04 | 20,946× (8,622), off by 2e-04 | over 20 s | - | - | - | - |
| C4/N10/seq | 4.95 | 250× (1,240) | 28× (139), off by 2e-04 | 467× (2,312) | 81× (402) | over 20 s | over 20 s | 461× (2,284) | over 20 s | 725× (3,589) | 17× (84.1) | over 20 s | 466× (2,309) | over 20 s | failed | failed | over 30 s | over 30 s | over 20 s | over 20 s | over 20 s | - | - | over 20 s |
| C4/N10/multi | 2.55 | 30× (75.5) | 56× (143), off by 2e-04 | 69× (176) | 55× (141) | 773× (1,968) | over 20 s | 2,863× (7,292) | - | 1,778× (4,528) | 395× (1,007) | over 20 s | 25× (64.9) | - | - | - | - | over 30 s | - | - | - | - | - | - |
| C4/N32/seq | 164 | over 60 s | 10× (1,679), off by 2e-04 | over 25 s |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C4/N32/multi | 19.6 | 83× (1,638) | 115× (2,254), off by 2e-04 | over 25 s |  |  |  |  |  |  |  |  | 84× (1,641) |  |  |  |  |  |  |  |  |  |  |  |
| C5 | 0.43 | 513× (221) | 540× (233), off by 2e-04 | over 25 s |  |  |  |  |  |  |  |  | 1,712× (738) |  |  |  |  |  |  |  |  |  |  |  |
| C6/common | 0.091 | 64× (5.79) | 48× (4.31), off by 6e-04 | 87× (7.92) | 102× (9.27) | 181× (16.5) | 5,020× (455) | 11× (0.97) | 215× (19.5) | 740× (67.1) | 84× (7.61) | failed | 130× (11.8) | 2.0× (0.19) | failed | failed | 6,199× (562), off by 6e-04 | 4,022× (365), off by 6e-04 | 9,113× (827), off by 6e-04 | 26,060× (2,364), off by 6e-04 | 8,702× (789), off by 6e-04 | - | - | 167× (15.2) |
| C6/fuse | 0.093 | 65× (6.04) | 58× (5.41), off by 4e-04 | 87× (8.08) | 106× (9.88) | 172× (16.0) | 4,765× (443) | 11× (1.02) | 226× (20.9) | 876× (81.4) | 83× (7.73) | failed | 126× (11.7) | wrong | failed | failed | 5,746× (534), off by 4e-04 | 4,689× (436), off by 4e-04 | 10,996× (1,022), off by 4e-04 | 57,240× (5,318), off by 4e-04 | 8,351× (776), off by 4e-04 | - | - | 163× (15.1) |
| C7 | 0.25 | 99× (24.6) | 15× (3.67), off by 4e-04 | 451× (112) | 8.9× (2.22) | 124× (30.9) | 1,422× (354) | 9.6× (2.38) | 1,424× (355) | 389× (97.0) | 34× (8.59) | failed | 96× (24.0) | 344× (85.8) | failed | 2,469× (615) | 503× (125), off by 4e-04 | 793× (198), off by 4e-04 | 3,396× (846), off by 4e-04 | 13,859× (3,454), off by 4e-04 | 1,993× (497), off by 4e-04 | - | - | 50× (12.4) |
| C8/sphere-box | 0.076 | 30× (2.29) | 102× (7.82), off by 1e-03 | 6.1× (0.47) | 21× (1.62) | 426× (32.6) | 124× (9.49) | 6.8× (0.52) | 24× (1.82) | 106× (8.07) | 58× (4.41) | failed | 34× (2.60) | wrong | failed | failed | 1,965× (150), off by 1e-03 | 34,814× (2,663), off by 1e-03 | 9,022× (690), off by 1e-03 | 4,014× (307), off by 1e-03 | 11,145× (853), off by 1e-03 | - | - | 305× (23.3) |
| C8/sphere+sphere | 0.067 | 107× (7.08) | 199× (13.2), off by 1e-03 | 5.0× (0.33) | 4.2× (0.28) | 1,048× (69.7) | 2,636× (175) | 6.8× (0.45) | 96× (6.41) | over 20 s | 159× (10.6) | failed | 85× (5.65) | 50× (3.34) | failed | failed | 4,811× (320), off by 9e-04 | over 30 s | 21,053× (1,400), off by 9e-04 | wrong | 28,640× (1,905), off by 9e-04 | - | - | 622× (41.3) |
| C8/cone-cylinder | 0.23 | 142× (32.8) | 12× (2.89), off by 4e-04 | 529× (122) | 8.6× (2.00) | 125× (28.8) | 1,324× (306) | 23× (5.20) | 277× (64.0) | 425× (98.3) | 267× (61.8) | - | 74× (17.0) | 105× (24.3) | failed | 7,610× (1,759) | 580× (134), off by 4e-04 | 983× (227), off by 4e-04 | 4,069× (941), off by 4e-04 | 21,505× (4,972), off by 4e-04 | 2,532× (585), off by 4e-04 | - | - | 73× (16.9) |
| C8/torus-box | 0.055 | 33× (1.81) | 327× (17.9), off by 8e-04 | 9.5× (0.52) | 29× (1.56) | 1,548× (84.5) | 235× (12.8) | 10× (0.55) | 222× (12.1) | over 20 s | 47× (2.58) | failed | 76× (4.14) | wrong | failed | failed | 5,312× (290), off by 8e-04 | 105,752× (5,774), off by 8e-04 | 23,803× (1,300), off by 8e-04 | 21,159× (1,155), off by 8e-04 | 44,711× (2,441), off by 8e-04 | - | - | 434× (23.7) |
| C8/torus*cylinder | 0.42 | 59× (24.9) | 16× (6.72), off by 6e-04 | 348× (147) | 5.8× (2.48) | 144× (60.9) | 928× (393) | 16× (6.64) | 835× (354) | 202× (85.6) | 148× (62.7) | wrong | 21× (8.74) | wrong | failed | failed | 467× (198), off by 6e-04 | 3,306× (1,401), off by 6e-04 | 3,006× (1,274), off by 6e-04 | 3,572× (1,514), off by 6e-04 | 3,672× (1,556), off by 6e-04 | - | - | 79× (33.5) |
| C9/L1/seq | 0.42 | 33× (13.9) | 1.8× (0.74) | 56× (23.4) | 22× (9.21) | 71× (29.7) | 11× (4.45) | 17× (7.19) | 17× (6.95) | 63× (26.3) | 27× (11.4) | 592× (249) | 67× (28.2) | 45× (19.0) | failed | failed | over 30 s | 42× (17.6) | 42× (17.8) | failed | 156× (65.7) | - | - | 5.0× (2.09) |
| C9/L1/multi | 0.41 | 28× (11.3) | 1.8× (0.73) | 43× (17.3) | 21× (8.62) | 38× (15.3) | 6.7× (2.71) | 77× (31.4) | - | 130× (53.0) | 27× (11.0) | 568× (231) | 58× (23.8) | - | - | - | - | 44× (17.9) | 30× (12.0) | 39× (16.0) | - | - | - | - |
| C9/L2/seq | 12.1 | 37× (444) | **0.9×** (11.3) | 112× (1,357) | 181× (2,187) | 447× (5,396) | 65× (780) | 47× (569) | 120× (1,453) | 114× (1,380) | 131× (1,587) | failed | 129× (1,559) | 80× (971) | failed | failed | over 30 s | 181× (2,189) | 321× (3,881) | failed | 376× (4,536) | - | - | 12× (146) |
| C9/L2/multi | 6.14 | 34× (207) | 2.1× (12.9) | 102× (625) | 189× (1,161) | 80× (492) | 76× (465) | 335× (2,057) | - | wrong | 66× (405) | failed | 88× (539) | - | - | - | - | 210× (1,287) | 184× (1,130) | 349× (2,140) | - | - | - | - |
| C9/L3/seq | 343 | over 60 s | **0.4×** (140) | over 25 s |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C9/L3/multi | 101 | 151× (15,306) | 2.1× (217) | 231× (23,415) |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C10/tangent-hole | 0.070 | 39× (2.70) | 23× (1.64), off by 1e-04 | 15× (1.01) | 26× (1.83) | 237× (16.5) | failed | 15× (1.07) | - | 101× (7.06) | failed | failed | 109× (7.58) | wrong | failed | failed | failed | 962× (67.1), off by 7e-05 | 10,941× (764), off by 1e-04 | 10,523× (734), off by 1e-04 | 2,340× (163), off by 1e-04 | - | - | 48× (3.38) |
| C10/tangent-boss | 0.057 | 28× (1.59) | 18× (1.05), off by 7e-05 | 7.8× (0.44) | 23× (1.34) | 199× (11.4) | 430× (24.5) | 11× (0.65) | 111× (6.30) | 22× (1.26) | 27× (1.55) | failed | 79× (4.50) | wrong | failed | failed | 342× (19.5), off by 7e-05 | 7,717× (440), off by 7e-05 | 16,430× (937), off by 7e-05 | wrong | 3,127× (178), off by 7e-05 | - | - | 56× (3.20) |
| C10/cyl+cyl-tangent | 0.061 | 57× (3.50) | 18× (1.08), off by 4e-04 | 15× (0.95) | 13× (0.82) | 352× (21.6) | 971× (59.6) | 22× (1.34) | 189× (11.6) | 193× (11.9) | 17× (1.06) | failed | 289× (17.7) | 488× (29.9) | failed | failed | 16× (0.96), off by 4e-04 | 1,770× (109), off by 4e-04 | 16,531× (1,015), off by 4e-04 | 30,522× (1,874), off by 4e-04 | 1,418× (87.1), off by 4e-04 | - | - | 84× (5.18) |
| C10/cyl-cyl-inner-tangent | 0.059 | 43× (2.54) | 37× (2.18), off by 4e-04 | 13× (0.79) | 1,064× (62.7) | 326× (19.2) | failed | 28× (1.63) | - | 109× (6.41) | failed | failed | wrong | wrong | failed | failed | failed | 2,012× (118), off by 9e-03 | 15,531× (915), off by 4e-04 | 46,033× (2,711), off by 4e-04 | 16,110× (949), off by 4e-04 | - | - | failed |
| C10/coincident-wall | 0.055 | 45× (2.46) | 71× (3.86), off by 1e-04 | 33× (1.82) | 95× (5.16) | 630× (34.3) | 745× (40.6) | 26× (1.44) | 538× (29.3) | 328× (17.9) | 35× (1.90) | 452× (24.6) | 789× (43.0) | 1,448× (78.9) | failed | failed | 2,463× (134), off by 1e-04 | 15,980× (871), off by 1e-04 | 17,973× (980), off by 1e-04 | 153,060× (8,342), off by 1e-04 | 31,373× (1,710), off by 1e-04 | - | - | 190× (10.4) |
| C10/same-hole-again | 0.038 | 40× (1.51) | 37× (1.41), off by 1e-04 | 41× (1.56) | 35× (1.30) | 909× (34.2) | 938× (35.3) | 89× (3.35) | 643× (24.2) | 221× (8.30) | 115× (4.33) | 480× (18.0) | 1,370× (51.5) | 1,688× (63.5) | failed | failed | 5,978× (225), off by 1e-04 | 26,309× (989), off by 1e-04 | 24,491× (921), off by 1e-04 | over 20 s | 23,362× (878), off by 1e-04 | - | - | failed |
| C11/fillet-box12 | no function | 5.72 | - | 15.4 | 7.56 | 137 | 1.45 | 0.36 | wrong | 71.4 | 59.4 | - | 4.05 | 2.72 | - | - | - | - | - | - | - | - | - | - |
| C11/bracket-fillet1 | no function | 6.10 | - | 0.81 | 3.93 | 60.4 | 3.73 | 9.44 | 7.24 | 12.0 | 1.58 | - | 1.08 | - | - | - | - | - | - | - | - | - | - | - |
| C11/bracket-fillet2 | no function | 11.5 | - | 8.30 | 11.9 | 57.1 | 25.5 | failed | failed | 50.3 | wrong | - | 5.04 | - | - | - | - | - | - | - | - | - | - | - |
| C11/chamfer-box12 | no function | 5.41 | - | 147 | wrong | 50.9 | 1.07 | - | 2,723 | 42.9 | 1.20 | - | failed | 0.084 | - | - | - | - | - | - | - | - | - | - |
| C12 | no function | 3.83 | - | 0.31 | 7.25 | 10.1 | 0.75 | 29.1 | 0.29 | 23.4 | 0.20 | - | 0.074 | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab-box | 0.65 | 35× (22.5) | - | - | - | - | - | - | - | - | - | - | 156× (101) | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab-slab | 2.53 | 32× (82.3) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab+slab | 3.33 | 23× (77.9) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab*slab | 2.55 | 36× (91.4) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C14/gap/1e-9 | 0.086 | 16× (1.34) | 1.6× (0.14), off by 5e-11 | 11× (0.95) | 15× (1.27) | 43× (3.74) | 5.1× (0.44) | 8.2× (0.71) | 2.5× (0.21) | 5.6× (0.48) | 11× (0.92) | 9.5× (0.82) | 46× (3.92) | 9.7× (0.84) | 14× (1.16) | 3.9× (0.33) | **1.0×** (0.090) | 17× (1.48) | 5.2× (0.45) | **0.9×** (0.080) | 24× (2.09) | - | - | 2.2× (0.19) |
| C14/overlap/1e-9 | 0.087 | 18× (1.54) | **1.4×** (0.12), off by 2e-11 | 11× (0.96) | 14× (1.20) | 43× (3.72) | 5.4× (0.47) | 10.0× (0.86) | 2.3× (0.20) | 5.3× (0.46) | 7.4× (0.64) | 6.7× (0.58) | 44× (3.83) | 9.6× (0.83) | failed | 4.6× (0.40) | 194× (16.8) | 78× (6.75) | 46× (4.00) | 16× (1.34) | 295× (25.5) | - | - | 2.3× (0.20) |
| C14/step/1e-9 | 0.11 | 28× (3.22) | **1.3×** (0.14), off by 2e-11 | 70× (8.00) | 23× (2.65) | 62× (7.08) | 8.1× (0.93) | 13× (1.47) | 4.1× (0.47) | 11× (1.27) | 13× (1.53) | 515× (59.0) | 39× (4.43) | 8.5× (0.97) | failed | over 20 s | 157× (17.9) | 169× (19.4) | 39× (4.50) | 20× (2.28) | 349× (40.0) | - | - | 3.1× (0.36) |
| C14/gap/1e-7 | 0.067 | 21× (1.40) | 1.8× (0.12), off by 5e-09 | 20× (1.35) | 13× (0.84) | 56× (3.76) | failed | 16× (1.05) | 3.1× (0.21) | 8.2× (0.55) | 11× (0.71) | 5.8× (0.39) | 19× (1.30) | 18× (1.23) | 1,102× (74.0) | 5.0× (0.34) | **1.3×** (0.089) | 21× (1.43) | 7.9× (0.53) | **1.2×** (0.081) | 38× (2.55) | - | - | 2.8× (0.19) |
| C14/overlap/1e-7 | 0.068 | 23× (1.58) | 1.7× (0.12), off by 2e-09 | 112× (7.56) | 12× (0.78) | 55× (3.72) | 7.4× (0.50) | 11× (0.75) | 3.3× (0.22) | 7.8× (0.53) | 9.1× (0.62) | 9.6× (0.65) | 60× (4.09) | 12× (0.83) | failed | 6.0× (0.40) | 126× (8.54) | 28× (1.89) | 44× (2.96) | 20× (1.36) | 401× (27.1) | - | - | 3.0× (0.20) |
| C14/step/1e-7 | 0.18 | 19× (3.46) | **0.8×** (0.14), off by 2e-09 | 47× (8.68) | 9.9× (1.82) | 38× (7.03) | failed | 8.8× (1.62) | 2.4× (0.45) | 7.4× (1.36) | failed | 201× (37.1) | 72× (13.3) | 6.8× (1.25) | failed | over 20 s | 99× (18.3) | 163× (30.1) | 20× (3.69) | 16× (3.04) | 240× (44.4) | - | - | 2.0× (0.38) |
| C14/gap/1e-5 | 0.055 | 11× (0.62) | 1.5× (0.085) | 12× (0.67) | 12× (0.63) | 68× (3.73) | 14× (0.79) | 18× (0.97) | failed | 5.8× (0.32) | 12× (0.66) | 5.6× (0.31) | 29× (1.58) | 8.7× (0.48) | 153× (8.40) | 6.2× (0.34) | 1.6× (0.089) | 27× (1.48) | 8.1× (0.44) | **1.5×** (0.081) | 41× (2.25) | - | - | 2.8× (0.16) |
| C14/overlap/1e-5 | 0.10 | 33× (3.45) | **1.2×** (0.12) | 9.4× (0.97) | 8.8× (0.91) | 36× (3.71) | 5.3× (0.55) | 12× (1.23) | 1.9× (0.20) | 3.4× (0.35) | 8.5× (0.88) | 5.1× (0.53) | 57× (5.90) | 8.9× (0.92) | 57× (5.89) | 4.4× (0.46) | 71× (7.30) | 72× (7.40) | 26× (2.68) | 11× (1.16) | 267× (27.6) | - | - | 2.4× (0.24) |
| C14/step/1e-5 | 0.14 | 25× (3.36) | 1.7× (0.23) | 54× (7.41) | 14× (1.87) | 86× (11.7) | 6.2× (0.85) | 11× (1.48) | failed | 8.3× (1.14) | 19× (2.56) | 144× (19.6) | 86× (11.7) | 7.4× (1.01) | failed | over 20 s | 139× (19.0) | 222× (30.3) | 40× (5.43) | 22× (2.93) | 216× (29.5) | - | - | failed |
| C14/gap/1e-3 | 0.070 | 11× (0.80) | 1.6× (0.11) | 9.2× (0.65) | 9.1× (0.64) | 51× (3.60) | 12× (0.82) | 15× (1.08) | 2.4× (0.17) | 4.6× (0.32) | 9.3× (0.65) | 3.8× (0.26) | 53× (3.75) | 6.9× (0.48) | 9.9× (0.69) | 4.8× (0.34) | **1.3×** (0.089) | 20× (1.42) | 7.3× (0.52) | **1.2×** (0.083) | 30× (2.07) | - | - | 2.2× (0.15) |
| C14/overlap/1e-3 | 0.11 | 31× (3.35) | **1.2×** (0.13) | 9.0× (0.96) | 8.5× (0.90) | 58× (6.16) | 5.2× (0.56) | 11× (1.13) | 3.3× (0.35) | 4.0× (0.43) | 7.1× (0.76) | 7.0× (0.75) | 54× (5.76) | 9.4× (1.00) | 21× (2.26) | 4.2× (0.45) | 113× (12.0) | 69× (7.40) | 35× (3.78) | 12× (1.28) | 165× (17.6) | - | - | 2.3× (0.25) |
| C14/step/1e-3 | 0.13 | 25× (3.24) | **1.4×** (0.18) | 8.9× (1.13) | 11× (1.43) | 77× (9.88) | 6.9× (0.88) | 11× (1.46) | 3.7× (0.47) | 8.6× (1.10) | 12× (1.52) | 282× (36.1) | 77× (9.77) | 8.3× (1.06) | failed | failed | 135× (17.2) | 198× (25.2) | 41× (5.29) | 30× (3.77) | 251× (32.0) | - | - | 3.0× (0.38) |
| C15/plate32 | 3.10 | 2,826× (8,760) | - | over 25 s |  |  |  |  |  |  |  |  | 489× (1,515) |  |  |  |  |  |  |  |  |  |  |  |
| C15/ball | 0.80 | 45× (35.7) | - | 165× (132) | 7.3× (5.86) | 3,905× (3,124) | 52× (41.2) | 74× (59.0) | 58× (46.6) | wrong | 27× (21.4) | failed | 189× (151) | - | failed | failed | - | - | - | - | - | - | - | - |
| C15/ring | 0.55 | 88× (48.3) | - | 209× (114) | 19× (10.2) | 1,061× (579) | 73× (39.9) | 121× (66.0) | 202× (110) | wrong | 18× (9.85) | - | 110× (60.3) | - | failed | failed | - | over 10 s | - | - | - | - | - | - |
| C15/slab | 2.79 | 26× (71.8) | - | - | - | - | - | - | - | - | - | - | 141× (394) | - | - | - | - | - | - | - | - | - | - | - |
| C15/rounded-block | no function | 4.01 | - | 77.5 | 2.01 | 4,607 | 11.5 | 13.7 | 135 | wrong | 1.94 | - | 22.2 | - | - | - | - | - | - | - | - | - | - | - |
| C15/bracket | no function | 4.74 | - | 53.9 | 1.93 | 434 | 8.75 | failed | failed | wrong | 5.57 | - | 18.8 | - | - | - | - | - | - | - | - | - | - | - |
| C16/mass/plate32 | 0.14 | 560× (77.5) | 19× (2.68), off by 2e-04 | over 25 s |  |  |  |  |  |  |  |  | 4,291× (594) |  |  |  |  |  |  |  |  |  |  |  |
| C16/mass/bracket | no function | 0.71 | - | 0.29 | 23.1 | 29.7 | 23.1 | failed | failed | 434 | wrong | - | 1.31 | - | - | - | - | - | - | - | - | - | - | - |
| C16/points/plate10 | 1.75 | 19,726× (34,544) | 15× (25.9) | over 25 s |  |  |  |  |  |  |  |  | 6,635× (11,620) |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/plate10 | 6.22 | 2,281× (14,188) | 223× (1,384) | over 25 s |  |  |  |  |  |  |  |  | 1,076× (6,693) |  |  |  |  |  |  |  |  |  |  |  |
| C16/points/ring | 2.79 | 1,146× (3,199) | 4.5× (12.6) | 311× (869) |  |  |  |  |  |  |  |  | 3,444× (9,612) |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/ring | 28.0 | 26× (742) | 22× (626) | 38× (1,058) |  |  |  |  |  |  |  |  | 199× (5,580) |  |  |  |  |  |  |  |  |  |  |  |
| C16/points/bracket | no function | 8,325 | - | 450 |  |  |  |  |  |  |  |  | 12,700 |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/bracket | no function | 1,795 | - | 829 |  |  |  |  |  |  |  |  | 5,165 |  |  |  |  |  |  |  |  |  |  |  |
| C17/export | 3.15 | 455× (1,434) | - | over 25 s |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C17/import | 17.5 | 213× (3,736) | - | over 25 s |  |  |  |  |  |  |  |  | 23× (397) |  |  |  |  |  |  |  |  |  |  |  |
| C19/boxes | 0.016 | 72× (1.16) | 2.6× (0.042), off by 4e-12 | 2.6× (0.041) | - | - | 37× (0.59) | - | - | - | - | - | 1.7× (0.028) | - | - | - | - | - | - | - | - | - | - | - |
| C19/boxes/again | 0.014 | 84× (1.15) | 3.2× (0.044), off by 4e-12 | 3.6× (0.049) | - | - | 33× (0.46) | - | - | - | - | - | 2.0× (0.028) | - | - | - | - | - | - | - | - | - | - | - |
| C19/rods | 0.014 | 251× (3.56) | 1,871× (26.6), off by 7e-07 | 6,884× (97.8) | - | - | 2,841× (40.3) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/rods/again | 0.013 | 265× (3.58) | 2,674× (36.1), off by 7e-07 | 449× (6.06) | - | - | 3,827× (51.7) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/rings | 0.018 | 329× (6.05) | over 30 s | 20,294× (373) | - | - | 3,357× (61.8) | - | - | - | - | - | wrong | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C19/rings/again | 0.017 | 364× (6.33) | over 30 s | 1,291× (22.5) | - | - | 3,237× (56.3) | - | - | - | - | - | wrong | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C19/cone-ring | 0.025 | 324× (8.06) | 62,471× (1,556), off by 9e-04 | 17,814× (444) | - | - | 6,310× (157) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/cone-ring/again | 0.022 | 357× (7.78) | 83,114× (1,812), off by 9e-04 | 11,600× (253) | - | - | 7,635× (166) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ball | 0.38 | 6.8× (2.60) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ball/again | 0.093 | 28× (2.61) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ring | 0.38 | 9.6× (3.62) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ring/again | 0.12 | 31× (3.61) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-slab | 4.13 | 8.9× (36.7) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-slab/again | 2.35 | 19× (44.1) | - | - | - | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/plate10-pin | 0.047 | 200× (9.43) | 64,041× (3,016), off by 3e-04 | 7,270× (342) | - | - | over 20 s | - | - | - | - | over 20 s | wrong | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C19/plate10-pin/again | 0.035 | 232× (8.14) | 59,244× (2,079), off by 3e-04 | 902× (31.6) | - | - | over 20 s | - | - | - | - | over 20 s | wrong | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C19/plate10-plate10 | 1.17 | 784× (917) | over 30 s | 2,760× (3,227) |  |  |  |  |  |  |  |  | 19× (22.1) |  |  |  |  |  |  |  |  |  |  |  |
| C19/plate10-plate10/again | 1.14 | 989× (1,130) | over 30 s | over 20 s | - | - | over 20 s | - | - | - | - | over 20 s | 19× (21.9) | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C19/random | 2.84 | wrong | over 30 s | 7,560× (21,468) |  |  |  |  |  |  |  |  | wrong |  |  |  |  |  |  |  |  |  |  |  |
| C20/assembly1000 | 1.70 | 441× (748) | - | over 25 s |  |  |  |  |  |  |  |  | - |  |  |  |  |  |  |  |  |  |  |  |
| C21/block-hole | 0.056 | not checked | - | 16× (0.88) | 36× (2.04) | - | 2,815× (158) | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C21/torus | 0.078 | not checked | - | 1,676× (131) | 73× (5.67) | - | 9,720× (758) | - | - | - | - | - | wrong | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C21/plate32 | 5.35 | over 60 s | - | over 25 s |  |  |  |  |  |  |  |  | wrong |  |  |  |  |  |  |  |  |  |  |  |
| C21/plate32-across | 2.29 | over 60 s | - | over 25 s |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C21/menger2 | 0.57 | not checked | - | 367× (210) | 170× (97.0) | - | 336× (192) | - | - | - | - | failed | **0.3×** (0.15) | - | - | - | - | - | - | - | - | - | - | - |
| C21/slab | 0.54 | not checked | - | - | - | - | - | - | - | - | - | - | 18× (9.67) | - | - | - | - | - | - | - | - | - | - | - |
| C22/block-hole | 0.12 | 30× (3.65) | 24× (2.94), off by 2e-05 | 63× (7.72) | 32× (3.94) | 365× (44.9) | 1,799× (221) | - | - | - | - | - | 29× (3.60) | - | - | - | - | - | - | - | - | - | - | - |
| C22/torus | 0.20 | 162× (31.7) | 171× (33.5), off by 8e-04 | 866× (169) | 46× (8.93) | 1,820× (356) | 4,615× (902) | - | - | - | - | - | 56× (11.0) | - | - | - | - | - | - | - | - | - | - | - |
| C22/plate32 | 11.0 | 76× (832) | 325× (3,577), off by 2e-04 | over 25 s |  |  |  |  |  |  |  |  | 43× (473) |  |  |  |  |  |  |  |  |  |  |  |
| C22/plate32-across | 4.50 | 138× (623) | 129× (580), off by 2e-04 | over 25 s |  |  |  |  |  |  |  |  | 101× (456) |  |  |  |  |  |  |  |  |  |  |  |
| C22/menger2 | 1.65 | 49× (80.5) | 3.0× (4.92) | 239× (394) | 206× (340) | 850× (1,404) | 145× (240) | - | - | - | - | failed | 32× (52.8) | - | - | - | - | - | - | - | - | - | - | - |
| C22/slab | 1.04 | 30× (31.1) | - | - | - | - | - | - | - | - | - | - | 65× (67.7) | - | - | - | - | - | - | - | - | - | - | - |
| C23/H50/build | 2.34 | 253× (592) | 120× (282), off by 7e-06 | 178× (416) | 99× (231) | over 20 s | over 20 s | 246× (577) | over 20 s | 206× (482) | 88× (206) | - | 97× (227) | over 20 s | failed | failed | over 30 s | over 30 s | over 20 s | over 20 s | over 20 s | - | - | 1,522× (3,565) |
| C23/H50/change | 1.55 | 294× (455) | 205× (318), off by 8e-06 | 354× (548) | 156× (242) | over 20 s | over 20 s | 363× (562) | over 20 s | 552× (855) | 138× (213) | - | 141× (219) | over 20 s | failed | failed | over 30 s | over 30 s | over 20 s | over 20 s | over 20 s | - | - | 2,575× (3,989) |
| C23/H100/build | 4.34 | 443× (1,924) | 247× (1,073), off by 1e-05 | 642× (2,788) | 340× (1,477) | over 20 s | over 20 s | 840× (3,648) | over 20 s | 756× (3,285) | 492× (2,136) | - | 212× (922) | over 20 s | failed | failed | over 30 s | over 10 s | over 20 s | over 20 s | over 20 s | - | - | over 20 s |
| C23/H100/change | 3.66 | 449× (1,640) | 252× (923), off by 1e-05 | 806× (2,946) | 544× (1,988) | over 20 s | over 20 s | 523× (1,913) | over 20 s | over 20 s | 407× (1,489) | - | 249× (910) | over 20 s | failed | failed | over 30 s | over 10 s | over 20 s | over 20 s | over 20 s | - | - | over 20 s |
| C23/H200/build | 9.04 | 961× (8,693) | 323× (2,925), off by 3e-05 | over 25 s |  | over 20 s |  |  |  |  |  |  | 360× (3,254) |  |  |  |  |  |  |  |  |  |  |  |
| C23/H200/change | 13.0 | 480× (6,237) | 278× (3,613), off by 3e-05 | over 25 s |  | over 20 s |  |  |  |  |  |  | 253× (3,284) |  |  |  |  |  |  |  |  |  |  |  |
| C24/place | 0.058 | 21× (1.18) | 49× (2.81), off by 2e-04 | 2,511× (144) |  |  |  |  |  |  |  |  | 968× (55.6) |  |  |  |  |  |  |  |  |  |  |  |
| C24/mass | 0.034 | 70× (2.40) | 19,696× (674), off by 2e-04 | 128,413× (4,392) |  |  |  |  |  |  |  |  | 43,124× (1,475) |  |  |  |  |  |  |  |  |  |  |  |
| C25/field-box | 0.91 | 39× (35.9) | - | 318× (290) | 1.8× (1.64) | - | - | - | - | - | - | - | 26× (23.3) | - | - | - | - | - | - | - | - | - | - | - |
| C25/field-field | 5.81 | 15× (88.1) | - | 182× (1,054) | **0.8×** (4.88) | - | - | - | - | - | - | - | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C25/field+field | 4.34 | 20× (88.9) | - | 101× (439) | **1.1×** (4.91) | - | - | - | - | - | - | - | 19× (82.9) | - | - | - | - | - | - | - | - | - | - | - |
| C26/grid3 | 2.87 | 17× (50.0) | 2.0× (5.71) | 19× (54.1) | 77× (220) | 130× (374) | 524× (1,502) | 134× (384) | - | 55× (158) | - | - | 25× (72.3) | - | - | - | - | 149× (428) | 7.7× (21.9) | 1.5× (4.39), off by 1e-02 | - | - | - | - |
| C26/grid7x4x4 | failed |  | 7.02 | 1,109 | 1,741 | 1,564 | over 20 s | 5,329 | - | 767 | - | - | 1,201 | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C26/grid6 | 11.3 | 55× (621) | **1.2×** (13.7) | 94× (1,055) | 286× (3,221) | 257× (2,893) | over 20 s | 236× (2,664) | - | 117× (1,322) | - |  | 489× (5,507) | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C26/grid10 | failed | 5,264 | 53.8 |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C26/wall6 | 2.49 | 23× (57.2) | 1.8× (4.49) | 27× (66.4) | 76× (189) | 224× (560) | 206× (514) | 78× (195) | - | 94× (234) | - |  | 44× (109) | - | - | - | - | 129× (321) | - | - | - | - | - | - |
| C26/wall20 | 28.0 | 38× (1,066) | **0.9×** (26.0) |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C27/read/bracket-5 | 0.38 | 19× (7.11) | - | 35× (13.3) | 61× (23.0) | 3,986× (1,509) | 64× (24.3) | 19× (7.18) | - | - | failed |  | 2.0× (0.76) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/bracket-5 | 0.081 | 41× (3.33) | - | 284× (22.9) | 13× (1.03) | 19,919× (1,609) | 1,242× (100) | 23× (1.82) | - | - | failed |  | 43× (3.45) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/bracket-6 | 0.39 | 24× (9.47) | - | 33× (12.9) | 52× (20.0) | over 20 s | 62× (24.2) | 14× (5.35) | - | - | failed |  | 1.9× (0.74) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/bracket-6 | 0.084 | 39× (3.30) | - | 188× (15.8) | 11× (0.95) | over 20 s | 1,072× (89.7) | 22× (1.84) | - | - | failed |  | 40× (3.32) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/wavy-5 | 2.54 | 8.7× (22.1) | - | 24× (61.7) | 29× (74.8) | 105× (266) | over 20 s | 10× (25.5) | - | - | failed |  | 1.7× (4.41) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/wavy-5 | 0.62 | 39× (24.4) | - | 157× (97.0) | 106× (65.6) | 402× (249) | over 20 s | 37× (23.1) | - | - | failed |  | 365× (226) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/wavy-6 | 2.84 | 12× (33.0) | - | 33× (92.8) | 95× (268) | 149× (423) | over 20 s | 5.4× (15.3) | - | - | failed |  | **0.9×** (2.48) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/wavy-6 | 0.54 | 45× (24.0) | - | 125× (67.7) | 326× (176) | 634× (342) | over 20 s | 27× (14.5) | - | - | failed |  | 331× (179) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C28/crossing | 0.55 | 64× (35.0) | - | - | - | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | 335× (184) | 1,063× (583) | - |
| C28/roof | 0.52 | 29× (15.1) | - | - | - | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | 278× (145) | 1,440× (752) | - |

## Memory by which the process grows at its peak, on one thread

The first column is Heartwood in MB. The others are factors, with MB in brackets.

| Case | Heartwood | OpenCASCADE 8.0.1 | Manifold 4.0.0 | springrep 2.6.1 | next.BREP 0.40.0 | SolidCraft 0.69.1 (solidcore) | arris 0.15.0 | cad-kernel 0.42.1 | anvil-brep 0.2.0 | SMLib (smlib-rs) | remus 2026.2.2 | keel 0.1 (f8b68bb) | brepkit 4.12.12 | vcad-kernel 0.10.0 | truck (32d7780) | monstertruck 0.4.3 | CGAL 6.2.1 corefinement | CGAL 6.2.1 Nef polyhedra | geogram 1.10.2 | Cherchi et al. (7bd6c26) | libigl 2.6.3 | SISL 4.7 (3eab298) | GoTools 5.0 (084589a) | SolveSpace (1afc496) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| C1 | 0.025 | 19× (0.48) | 0.25 | 0.025 | 0.049 | 36× (0.89) | 208× (5.11) | 0.078 | 12× (0.30) | 0.098 | 0.020 |  | 0.18 | 47× (1.16) | over 20 s | 110× (2.70) | 69× (1.70) | 96× (2.35) | 54× (1.31) | 4,842× (119) | 197× (4.83) | - | - | 0.20 |
| C2 | 0.029 | 28× (0.82) | 0.012 | 0.025 | 23× (0.65) | 42× (1.20) | 0.11 | 0.14 | 0.012 | 0.23 | 11× (0.32) |  | 0.16 | 0.029 | 0.070 | 0.12 | 0.012 | 0.22 | 0.029 | 4,108× (118) | 0.000 | - | - | 0.16 |
| C3 | 0.029 | 17× (0.49) | 0.000 | 0.12 | 21× (0.60) | 29× (0.83) | 0.11 | 0.025 | 0.000 | 17× (0.49) | 0.24 |  | 0.004 | 0.025 | failed | failed | 0.020 | 0.25 | 0.020 | wrong | 0.070 | - | - | 0.086 |
| C4/N4/seq | 0.10 | 7.9× (0.81) | 55× (5.66) | 15× (1.49) | 14× (1.45) | 38× (3.92) | over 20 s | 12× (1.22) | 10× (1.03) | 7.9× (0.81) | 11× (1.09) |  | 13× (1.31) | 89× (9.12) | over 20 s | over 45 s | 370× (37.9) | over 30 s | over 45 s | over 45 s | over 45 s | - | - | 39× (4.02) |
| C4/N4/multi | 0.16 | 17× (2.61) | 43× (6.62) | 5.7× (0.88) | 16× (2.54) | 13× (1.99) | 217× (33.8) | 10× (1.57) | - | 24× (3.74) | 9.3× (1.45) |  | 8.4× (1.31) | - | - | - | - | 384× (59.8) | 148× (23.1) | over 20 s | - | - | - | - |
| C4/N10/seq | 0.41 | 6.9× (2.83) | 75× (30.6) | 19× (7.62) | 57× (23.3) | over 45 s | over 20 s | 13× (5.32) | over 20 s | 9.5× (3.88) | 56× (23.1) |  | 33× (13.4) | over 45 s | failed | failed | over 45 s | over 45 s | over 45 s | over 45 s | over 45 s | - | - | over 45 s |
| C4/N10/multi | 1.20 | 12× (14.8) | 32× (38.5) | 4.2× (5.05) | 17× (20.5) | 7.4× (8.93) | over 20 s | over 20 s | - | 19× (22.9) | 4.8× (5.75) |  | 3.8× (4.53) | - | - | - | - | over 45 s | - | - | - | - | - | - |
| C4/N32/seq | 4.08 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C4/N32/multi | 12.3 | 12× (149) |  |  |  |  |  |  |  |  |  |  | 3.0× (36.6) |  |  |  |  |  |  |  |  |  |  |  |
| C5 | 0.14 | 124× (17.8) |  |  |  |  |  |  |  |  |  |  | 157× (22.5) |  |  |  |  |  |  |  |  |  |  |  |
| C6/common | 0.025 | 32× (0.78) | 45× (1.11) | 0.061 | 268× (6.59) | 41× (1.02) | 400× (9.84) | 11× (0.27) | 0.078 | 16× (0.40) | 32× (0.78) |  | 47× (1.16) | 11× (0.27) | failed | failed | 123× (3.02) | 179× (4.41) | 71× (1.74) | 4,888× (120) | 410× (10.1) | - | - | 0.23 |
| C6/fuse | 0.025 | 29× (0.72) | 65× (1.59) | 0.082 | 296× (7.28) | 32× (0.78) | 380× (9.33) | 0.20 | 0.082 | 17× (0.43) | 40× (0.98) |  | 48× (1.17) | wrong | failed | failed | 134× (3.30) | 284× (6.99) | 87× (2.14) | 4,888× (120) | 406× (9.98) | - | - | 0.17 |
| C7 | 0.045 | 20× (0.91) | 27× (1.21) | 27× (1.20) | 368× (16.6) | 55× (2.47) | 174× (7.84) | 0.14 | 27× (1.23) | 14× (0.65) | 11× (0.49) |  | 0.004 | 56× (2.51) | failed | 95× (4.28) | 56× (2.54) | 136× (6.12) | 38× (1.72) | 2,658× (120) | 184× (8.31) | - | - | 0.090 |
| C8/sphere-box | 0.025 | 31× (0.77) | 98× (2.40) | 0.10 | 101× (2.49) | 45× (1.10) | 40× (0.97) | 0.057 | 0.020 | 0.21 | 24× (0.59) |  | 0.12 | wrong | failed | failed | 269× (6.61) | 2,961× (72.8) | 246× (6.06) | 5,412× (133) | 1,215× (29.9) | - | - | 12× (0.29) |
| C8/sphere+sphere | 0.012 | 39× (0.48) | 360× (4.42) | 0.029 | 0.061 | 91× (1.11) | 338× (4.16) | 0.057 | 0.12 | over 20 s | 77× (0.95) |  | 51× (0.63) | 44× (0.54) | failed | failed | 913× (11.2) | over 30 s | 924× (11.4) | wrong | 4,964× (61.0) | - | - | 56× (0.69) |
| C8/cone-cylinder | 0.045 | 34× (1.53) | 13× (0.57) | 25× (1.14) | 149× (6.72) | 50× (2.27) | over 20 s | 0.19 | 23× (1.03) | 13× (0.57) | 19× (0.87) |  | 8.6× (0.39) | 55× (2.47) | failed | 269× (12.1) | 51× (2.30) | 105× (4.74) | 36× (1.63) | 2,665× (120) | 193× (8.71) | - | - | 6.0× (0.27) |
| C8/torus-box | 0.025 | 18× (0.43) | 281× (6.91) | 0.094 | 370× (9.09) | 104× (2.55) | 78× (1.92) | 0.000 | 0.21 | over 20 s | 0.18 |  | 0.13 | wrong | failed | failed | 444× (10.9) | 5,202× (128) | 529× (13.0) | 6,072× (149) | 2,459× (60.4) | - | - | 31× (0.76) |
| C8/torus*cylinder | 0.090 | 8.7× (0.78) | 18× (1.65) | 13× (1.21) | 120× (10.8) | 55× (4.92) | 53× (4.74) | 0.12 | 18× (1.59) | 9.0× (0.81) | 8.0× (0.72) |  | 4.0× (0.36) | wrong | failed | failed | 70× (6.32) | 289× (26.0) | 145× (13.1) | 1,667× (150) | 709× (63.9) | - | - | 8.5× (0.77) |
| C9/L1/seq | 0.15 | 9.6× (1.41) | 0.078 | 6.5× (0.95) | 19× (2.79) | 25× (3.75) | 2.2× (0.32) | 5.2× (0.77) | 0.090 | 5.7× (0.84) | 9.7× (1.43) |  | 5.0× (0.74) | 7.9× (1.16) | failed | failed | over 45 s | 4.6× (0.68) | 0.17 | failed | 7.4× (1.09) | - | - | 5.4× (0.79) |
| C9/L1/multi | 0.16 | 11× (1.81) | 0.061 | 6.1× (0.97) | 19× (2.97) | 17× (2.77) | 1.8× (0.28) | 4.5× (0.72) | - | 5.8× (0.93) | 10× (1.66) |  | 4.1× (0.66) | - | - | - | - | 4.5× (0.71) | 0.14 | 738× (118) | - | - | - | - |
| C9/L2/seq | 2.36 | 2.7× (6.47) | **0.4×** (0.87) | 5.1× (12.0) | 8.8× (20.8) | 15× (35.5) | 1.9× (4.56) | 2.8× (6.57) | **1.1×** (2.58) | 4.0× (9.52) | 8.1× (19.0) |  | 4.4× (10.5) | 7.3× (17.2) | failed | failed | over 45 s | 4.1× (9.63) | **0.6×** (1.41) | failed | 6.6× (15.7) | - | - | 4.4× (10.3) |
| C9/L2/multi | 2.77 | 11× (30.8) | **0.6×** (1.58) | 4.3× (11.8) | 7.4× (20.6) | 8.1× (22.6) | 1.6× (4.44) | 22× (61.0) | - | wrong | 5.0× (13.9) |  | 2.6× (7.14) | - | - | - | - | 3.6× (9.87) | **0.9×** (2.41) | 43× (120) | - | - | - | - |
| C9/L3/seq | 17.8 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C9/L3/multi | 35.6 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C10/tangent-hole | 0.025 | 31× (0.77) | 12× (0.28) | 0.17 | 48× (1.19) | 25× (0.61) | failed | 0.15 | - | 0.13 | failed |  | 0.004 | wrong | failed | failed | failed | 95× (2.34) | 48× (1.18) | 4,840× (119) | 198× (4.88) | - | - | 0.11 |
| C10/tangent-boss | 0.041 | 10× (0.43) | 0.20 | 0.22 | 13× (0.52) | 24× (0.98) | 65× (2.65) | 0.20 | 0.012 | 0.15 | 6.9× (0.28) |  | 0.16 | wrong | failed | failed | 25× (1.01) | 35× (1.44) | 24× (0.97) | wrong | 72× (2.95) | - | - | 0.11 |
| C10/cyl+cyl-tangent | 0.025 | 19× (0.47) | 14× (0.36) | 0.041 | 25× (0.61) | 30× (0.75) | 384× (9.42) | 0.17 | 14× (0.34) | 0.057 | 0.025 |  | 0.15 | 67× (1.64) | failed | failed | 16× (0.38) | 89× (2.18) | 43× (1.06) | 58× (1.43) | 119× (2.93) | - | - | 0.23 |
| C10/cyl-cyl-inner-tangent | 0.025 | 15× (0.37) | 20× (0.50) | 0.074 | 84× (2.07) | 35× (0.86) | failed | 0.000 | - | 0.098 | failed |  | wrong | wrong | failed | failed | failed | 140× (3.43) | 99× (2.43) | 4,875× (120) | 373× (9.18) | - | - | failed |
| C10/coincident-wall | 0.000 | 503,808× (0.50) | 876,544× (0.88) | 303,104× (0.30) | 720,896× (0.72) | 692,224× (0.69) | 4,993,024× (4.99) | 0.19 | 0.029 | 266,240× (0.27) | 270,336× (0.27) |  | 17,993,728× (18.0) | 1,466,368× (1.47) | failed | failed | 3,477,504× (3.48) | 3,223,552× (3.22) | 1,507,328× (1.51) | 120,627,200× (121) | 11,554,816× (11.6) | - | - | 413,696× (0.41) |
| C10/same-hole-again | 0.000 | 430,080× (0.43) | 0.17 | 0.17 | 626,688× (0.63) | 913,408× (0.91) | 4,907,008× (4.91) | 0.22 | 0.19 | 0.22 | 286,720× (0.29) |  | 23,928,832× (23.9) | 1,298,432× (1.30) | failed | failed | 3,207,168× (3.21) | 2,355,200× (2.36) | 1,171,456× (1.17) | over 20 s | 13,213,696× (13.2) | - | - | failed |
| C11/fillet-box12 | no function | 0.15 | - | 0.71 | 1.51 | 4.71 | 0.13 | 0.045 | wrong | 1.34 | 0.54 |  | 0.26 | 1.69 | - | - | - | - | - | - | - | - | - | - |
| C11/bracket-fillet1 | no function | 0.070 | - | 0.14 | 0.49 | 2.25 | 0.69 | 0.69 | 0.049 | 0.43 | 0.12 |  | 0.23 | - | - | - | - | - | - | - | - | - | - | - |
| C11/bracket-fillet2 | no function | 0.27 | - | 0.27 | 2.35 | 3.04 | 2.12 | failed | failed | 1.10 | wrong |  | 0.13 | - | - | - | - | - | - | - | - | - | - | - |
| C11/chamfer-box12 | no function | 0.057 | - | 1.56 | wrong | 3.69 | 0.12 | - | 1.77 | 1.69 | 0.20 |  | failed | 0.008 | - | - | - | - | - | - | - | - | - | - |
| C12 | no function | 0.45 | - | 0.045 | 1.81 | 1.56 | 0.066 | 1.93 | 0.025 | 0.59 | 0.086 |  | 0.000 | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab-box | 0.21 | 14× (3.08) | - | - | - | - | over 20 s | - | - | - | - |  | 4.6× (0.98) | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab-slab | 0.41 | 24× (9.76) | - | - | - | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab+slab | 0.41 | 24× (9.72) | - | - | - | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab*slab | 0.43 | 22× (9.71) | - | - | - | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C14/gap/1e-9 | 0.025 | 27× (0.66) | 0.000 | 12× (0.30) | 17× (0.43) | 28× (0.69) | 0.11 | 0.13 | 0.000 | 10× (0.26) | 0.20 |  | 0.082 | 0.033 | 0.000 | 0.000 | 0.012 | 11× (0.26) | 0.033 | 0.045 | 0.041 | - | - | 0.086 |
| C14/overlap/1e-9 | 0.025 | 23× (0.56) | 0.012 | 13× (0.33) | 16× (0.39) | 24× (0.60) | 0.10 | 0.094 | 0.000 | 12× (0.29) | 0.16 |  | 0.000 | 0.020 | failed | 0.074 | 0.025 | 12× (0.30) | 0.057 | 4,792× (118) | 0.082 | - | - | 0.086 |
| C14/step/1e-9 | 0.025 | 26× (0.65) | 0.000 | 0.22 | 34× (0.85) | 50× (1.24) | 0.10 | 0.16 | 0.074 | 16× (0.39) | 19× (0.47) |  | 0.25 | 0.045 | failed | over 45 s | 0.037 | 14× (0.35) | 0.078 | 4,794× (118) | 0.21 | - | - | 0.22 |
| C14/gap/1e-7 | 0.025 | 23× (0.57) | 0.000 | 14× (0.34) | 18× (0.43) | 28× (0.68) | failed | 0.11 | 0.025 | 11× (0.28) | 0.16 |  | 0.14 | 0.033 | 0.000 | 0.045 | 0.012 | 10× (0.25) | 0.033 | 0.045 | 0.020 | - | - | 0.086 |
| C14/overlap/1e-7 | 0.025 | 19× (0.47) | 0.000 | 14× (0.34) | 17× (0.43) | 22× (0.53) | 0.086 | 0.098 | 0.000 | 12× (0.29) | 14× (0.35) |  | 0.094 | 0.025 | failed | 0.074 | 0.029 | 13× (0.32) | 0.074 | 4,792× (118) | 0.13 | - | - | 0.14 |
| C14/step/1e-7 | 0.033 | 16× (0.54) | 0.012 | 13× (0.43) | 55× (1.81) | 41× (1.34) | failed | 0.17 | 0.000 | 11× (0.37) | failed |  | 0.004 | 0.045 | failed | over 45 s | 0.049 | 12× (0.39) | 0.13 | 3,594× (118) | 0.23 | - | - | 0.22 |
| C14/gap/1e-5 | 0.025 | 0.20 | 0.000 | 12× (0.29) | 16× (0.39) | 28× (0.68) | 0.094 | 0.070 | failed | 13× (0.31) | 0.20 |  | 0.10 | 0.000 | 0.000 | 0.000 | 0.012 | 10× (0.26) | 0.033 | 0.057 | 0.045 | - | - | 0.078 |
| C14/overlap/1e-5 | 0.025 | 31× (0.77) | 0.000 | 11× (0.26) | 17× (0.43) | 26× (0.64) | 0.10 | 0.14 | 0.025 | 10× (0.26) | 12× (0.28) |  | 0.10 | 0.045 | 0.10 | 0.074 | 0.033 | 13× (0.32) | 0.070 | 4,793× (118) | 0.12 | - | - | 0.15 |
| C14/step/1e-5 | 0.025 | 25× (0.62) | 0.012 | 14× (0.34) | 62× (1.52) | 56× (1.37) | 0.12 | 0.16 | failed | 16× (0.39) | 26× (0.63) |  | 18× (0.43) | 0.049 | failed | over 45 s | 0.045 | 13× (0.33) | 0.098 | 4,792× (118) | 0.14 | - | - | failed |
| C14/gap/1e-3 | 0.025 | 0.18 | 0.000 | 12× (0.29) | 0.000 | 28× (0.70) | 0.14 | 0.053 | 0.000 | 13× (0.31) | 0.22 |  | 0.086 | 0.000 | 0.000 | 0.037 | 0.012 | 0.21 | 0.041 | 0.045 | 0.045 | - | - | 0.078 |
| C14/overlap/1e-3 | 0.025 | 31× (0.77) | 0.000 | 12× (0.28) | 32× (0.78) | 33× (0.80) | 0.11 | 0.14 | 0.070 | 13× (0.32) | 10× (0.26) |  | 0.11 | 0.045 | 0.000 | 0.053 | 0.025 | 12× (0.29) | 0.078 | 4,791× (118) | 0.13 | - | - | 0.16 |
| C14/step/1e-3 | 0.025 | 28× (0.70) | 0.029 | 14× (0.34) | 44× (1.08) | 47× (1.16) | 0.14 | 0.14 | 0.000 | 16× (0.39) | 0.21 |  | 0.22 | 0.033 | failed | failed | 0.066 | 17× (0.42) | 0.066 | 4,794× (118) | 10× (0.26) | - | - | 0.21 |
| C15/plate32 | 15.9 | 85× (1,357) |  |  |  |  |  |  |  |  |  |  | 3.1× (49.8) |  |  |  |  |  |  |  |  |  |  |  |
| C15/ball | 1.13 | 12× (14.1) | - | 5.1× (5.74) | 4.2× (4.80) | 7.0× (7.91) | 2.9× (3.27) | 2.5× (2.87) | **1.2×** (1.31) | wrong | 6.1× (6.86) |  | 7.7× (8.73) | - | failed | failed | - | - | - | - | - | - | - | - |
| C15/ring | 1.16 | 14× (16.7) | - | 4.9× (5.67) | 18× (20.9) | 7.9× (9.12) | 1.6× (1.84) | 3.1× (3.53) | 2.5× (2.83) | wrong | 5.9× (6.80) |  | 5.5× (6.32) | - | failed | failed | - | - | - | - | - | - | - | - |
| C15/slab | 1.48 | 12× (18.5) | - | - | - | - | - | - | - | - | - |  | 7.1× (10.5) | - | - | - | - | - | - | - | - | - | - | - |
| C15/rounded-block | no function | 7.63 | - | 1.01 | 2.42 | 7.45 | 0.78 | 1.50 | 2.68 | wrong | 1.79 |  | 2.38 | - | - | - | - | - | - | - | - | - | - | - |
| C15/bracket | no function | 8.53 | - | 0.93 | 2.05 | 4.34 | 0.21 | failed | failed | wrong | 1.93 |  | 1.63 | - | - | - | - | - | - | - | - | - | - | - |
| C16/mass/plate32 | 0.004 | 0.000 |  |  |  |  |  |  |  |  |  |  | 206× (0.84) |  |  |  |  |  |  |  |  |  |  |  |
| C16/mass/bracket | no function | 0.000 | - | 0.037 | 0.000 | 0.20 | 0.000 | failed | failed | 0.000 | wrong |  | 0.000 | - | - | - | - | - | - | - | - | - | - | - |
| C16/points/plate10 | 3.76 | over 55 s |  |  |  |  |  |  |  |  |  |  | **0.1×** (0.27) |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/plate10 | 19.1 | over 55 s |  |  |  |  |  |  |  |  |  |  | **0.0×** (0.20) |  |  |  |  |  |  |  |  |  |  |  |
| C16/points/ring | 3.85 | **0.0×** (0.14) |  |  |  |  |  |  |  |  |  |  | **0.0×** (0.074) |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/ring | 11.5 | **0.0×** (0.27) |  |  |  |  |  |  |  |  |  |  | **0.0×** (0.000) |  |  |  |  |  |  |  |  |  |  |  |
| C16/points/bracket | no function | 0.14 |  |  |  |  |  |  |  |  |  |  | 0.070 |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/bracket | no function |  |  |  |  |  |  |  |  |  |  |  | 0.057 |  |  |  |  |  |  |  |  |  |  |  |
| C17/export | 5.74 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C17/import | 6.42 |  |  |  |  |  |  |  |  |  |  |  | 2.1× (13.7) |  |  |  |  |  |  |  |  |  |  |  |
| C19/boxes | 0.000 | 0.020 | 0.000 | 0.000 | - | - | 1,511,424× (1.51) | - | - | - | - |  | 0.000 | - | - | - | - | - | - | - | - | - | - | - |
| C19/boxes/again | 0.000 | 0.037 | 0.000 | 0.041 | - | - | 1,482,752× (1.48) | - | - | - | - |  | 0.000 | - | - | - | - | - | - | - | - | - | - | - |
| C19/rods | 0.000 | 0.020 | 0.000 | 458,752× (0.46) | - | - | 6,242,304× (6.24) | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/rods/again | 0.000 | 0.016 | 0.000 | 0.15 | - | - | 5,844,992× (5.84) | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/rings | 0.025 | 0.000 | over 40 s | 409× (10.1) | - | - | 19× (0.47) | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/rings/again | 0.000 | 0.000 | over 40 s | 290,816× (0.29) | - | - | 266,240× (0.27) | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/cone-ring | 0.025 | 0.000 | 0.21 | 307× (7.55) | - | - | 156× (3.82) | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/cone-ring/again | 0.000 | 0.000 | 0.21 | 3,592,192× (3.59) | - | - | 3,653,632× (3.65) | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ball | 0.17 | 6.4× (1.08) | - | - | - | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ball/again | 0.000 | 1,028,096× (1.03) | - | - | - | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ring | 0.17 | 5.0× (0.85) | - | - | - | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ring/again | 0.000 | 696,320× (0.70) | - | - | - | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-slab | 0.35 | 4.0× (1.40) | - | - | - | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-slab/again | 0.000 | 1,404,928× (1.40) | - | - | - | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/plate10-pin | 0.000 | 0.14 | 2,576,384× (2.58) | 10,547,200× (10.5) | - | - | over 20 s | - | - | - | - |  | wrong | - | - | - | - | over 45 s | - | - | - | - | - | - |
| C19/plate10-pin/again | 0.000 | 0.086 | 2,592,768× (2.59) | 495,616× (0.50) | - | - | over 20 s | - | - | - | - |  | wrong | - | - | - | - | over 45 s | - | - | - | - | - | - |
| C19/plate10-plate10 | 0.074 |  |  |  |  |  |  |  |  |  |  |  | 7.3× (0.54) |  |  |  |  |  |  |  |  |  |  |  |
| C19/plate10-plate10/again | 0.000 | 0.16 | over 40 s | over 20 s | - | - | over 20 s | - | - | - | - |  | 0.17 | - | - | - | - | over 45 s | - | - | - | - | - | - |
| C19/random | 0.53 |  |  |  |  |  |  |  |  |  |  |  | wrong |  |  |  |  |  |  |  |  |  |  |  |
| C20/assembly1000 | 1.84 |  |  |  |  |  |  |  |  |  |  |  | - |  |  |  |  |  |  |  |  |  |  |  |
| C21/block-hole | 0.025 | not checked | - | 0.20 | 80× (1.97) | - | 349× (8.59) | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C21/torus | 0.057 | not checked | - | 24× (1.35) | 366× (21.0) | - | 161× (9.21) | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C21/plate32 | 3.17 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C21/plate32-across | 0.49 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C21/menger2 | 0.34 | not checked | - | 16× (5.52) | 27× (9.01) | - | 6.8× (2.30) | - | - | - | - |  | **0.0×** (0.012) | - | - | - | - | - | - | - | - | - | - | - |
| C21/slab | 0.14 | not checked | - | - | - | - | - | - | - | - | - |  | 0.004 | - | - | - | - | - | - | - | - | - | - | - |
| C22/block-hole | 0.025 | 34× (0.84) | 16× (0.39) | 0.22 | 116× (2.84) | 59× (1.46) | 200× (4.92) | - | - | - | - |  | 25× (0.62) | - | - | - | - | - | - | - | - | - | - | - |
| C22/torus | 0.19 | 4.8× (0.92) | 52× (10.0) | 10× (1.93) | 105× (20.3) | 48× (9.23) | 36× (6.97) | - | - | - | - |  | 2.7× (0.52) | - | - | - | - | - | - | - | - | - | - | - |
| C22/plate32 | 6.97 |  |  |  |  |  |  |  |  |  |  |  | 4.5× (31.3) |  |  |  |  |  |  |  |  |  |  |  |
| C22/plate32-across | 1.56 |  |  |  |  |  |  |  |  |  |  |  | 15× (24.0) |  |  |  |  |  |  |  |  |  |  |  |
| C22/menger2 | 1.12 | **1.2×** (1.30) | **0.5×** (0.56) | 6.2× (6.99) |  | 32× (35.6) | 2.0× (2.24) | - | - | - | - |  | 5.1× (5.77) | - | - | - | - | - | - | - | - | - | - | - |
| C22/slab | 0.16 | 17× (2.73) | - | - |  | - | - | - | - | - | - |  | 8.0× (1.31) | - | - | - | - | - | - | - | - | - | - | - |
| C23/H50/build | 0.50 | 4.4× (2.17) | 24× (11.9) | 11× (5.38) |  | over 45 s | over 20 s | 7.3× (3.63) | over 20 s | 5.8× (2.85) | 23× (11.4) |  | 11× (5.69) | over 45 s | failed | failed | - | over 45 s | over 45 s | failed | over 45 s | - | - | 4.6× (2.28) |
| C23/H50/change | 0.41 | 5.3× (2.16) | 30× (12.2) | 12× (4.80) |  | over 45 s | over 20 s | 8.0× (3.26) | over 20 s | 6.4× (2.63) | 26× (10.6) |  | 14× (5.58) | over 45 s | failed | failed | - | over 45 s | failed | failed | over 45 s | - | - | 25× (10.3) |
| C23/H100/build | 0.81 | 4.1× (3.31) | 27× (22.0) | 11× (8.84) |  | over 45 s | over 20 s | 6.9× (5.58) | over 20 s | 7.1× (5.76) | 39× (31.7) |  | 20× (16.5) | over 45 s | failed | failed | - | over 45 s | over 45 s | failed | over 45 s | - | - | over 20 s |
| C23/H100/change | 0.71 | 4.4× (3.14) | 33× (23.6) | 12× (8.81) |  | over 45 s | over 20 s | 7.7× (5.46) | over 20 s | over 20 s | 44× (31.3) |  | 24× (16.8) | over 45 s | failed | failed | - | over 45 s | failed | failed | over 45 s | - | - | over 20 s |
| C23/H200/build | 1.47 |  |  |  |  | over 45 s |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C23/H200/change | 1.56 |  |  |  |  | over 45 s |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C24/place | 0.42 |  |  |  |  |  |  |  |  |  |  |  | 74× (30.9) |  |  |  |  |  |  |  |  |  |  |  |
| C24/mass | 0.000 |  |  |  |  |  |  |  |  |  |  |  | 0.012 |  |  |  |  |  |  |  |  |  |  |  |
| C25/field-box | 0.22 | 13× (2.91) | - | 21× (4.46) |  | - | - | - | - | - | - |  | 4.2× (0.92) | - | - | - | - | - | - | - | - | - | - | - |
| C25/field-field | 0.25 | 49× (12.3) | - | 37× (9.29) |  | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C25/field+field | 0.25 | 49× (12.3) | - | 32× (7.91) |  | - | - | - | - | - | - |  | 34× (8.54) | - | - | - | - | - | - | - | - | - | - | - |
| C26/grid3 | 1.03 | 6.9× (7.12) | **0.3×** (0.34) | 1.8× (1.86) |  | 6.9× (7.14) | 4.8× (4.95) | 2.7× (2.78) | - | 1.9× (2.00) | - |  | 3.1× (3.24) | - | - | - | - | **0.8×** (0.86) | **0.1×** (0.13) | **0.2×** (0.23) | - | - | - | - |
| C26/grid7x4x4 | failed | 41.1 | 0.93 | 5.84 |  | 20.4 | over 20 s | 22.6 | - | 5.94 | - |  | 14.1 | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C26/grid6 | 2.72 | 32× (86.3) | **0.6×** (1.63) | 3.5× (9.40) |  | 15× (39.9) | over 20 s | 18× (48.9) | - | 4.0× (11.0) | - |  | over 30 s | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C26/grid10 | failed |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C26/wall6 | 1.30 | 7.0× (9.13) | **0.4×** (0.46) | 2.4× (3.14) |  | 6.0× (7.84) | 2.3× (3.04) | 2.1× (2.77) | - | 1.7× (2.20) | - |  | 2.5× (3.23) | - | - | - | - | **0.7×** (0.93) | - | - | - | - | - | - |
| C26/wall20 | 4.78 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C27/read/bracket-5 | 0.11 | 7.3× (0.84) | - | 15× (1.75) |  | 55× (6.30) | 2.6× (0.30) | 6.3× (0.72) | - | - | failed |  | 0.20 | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/bracket-5 | 0.000 | 475,136× (0.48) | - | 970,752× (0.97) |  | 3,129,344× (3.13) | 6,836,224× (6.84) | 0.25 | - | - | failed |  | 0.16 | over 45 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/bracket-6 | 0.033 | 23× (0.77) | - | 50× (1.65) |  | over 45 s | 9.8× (0.32) | 18× (0.58) | - | - | failed |  | 0.23 | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/bracket-6 | 0.000 | 475,136× (0.48) | - | 1,212,416× (1.21) |  | over 45 s | 7,118,848× (7.12) | 270,336× (0.27) | - | - | failed |  | 0.15 | over 45 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/wavy-5 | 0.57 | 3.9× (2.20) | - | 7.2× (4.04) |  | 12× (6.98) | over 20 s | 4.9× (2.76) | - | - | failed |  | 1.6× (0.89) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/wavy-5 | 0.16 | 18× (2.90) | - | 16× (2.54) |  | 32× (5.07) | over 20 s | 2.2× (0.35) | - | - | failed |  | 18× (2.80) | over 45 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/wavy-6 | 0.60 | 3.5× (2.10) | - | 6.7× (4.00) |  | 11× (6.34) | over 20 s | 4.4× (2.62) | - | - | failed |  | **1.1×** (0.66) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/wavy-6 | 0.13 | 20× (2.66) | - | 22× (2.90) |  | 26× (3.41) | over 20 s | 2.5× (0.33) | - | - | failed |  | 19× (2.45) | over 45 s | - | - | - | - | - | - | - | - | - | - |
| C28/crossing | 0.30 | 5.5× (1.65) | - | - |  | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C28/roof | 0.29 | 4.7× (1.38) | - | - |  | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |

## Memory that a result adds while the solids that it came from are still there

The first column is Heartwood in kB. The others are factors, with kB in brackets.

| Case | Heartwood | OpenCASCADE 8.0.1 | Manifold 4.0.0 | springrep 2.6.1 | next.BREP 0.40.0 | SolidCraft 0.69.1 (solidcore) | arris 0.15.0 | cad-kernel 0.42.1 | anvil-brep 0.2.0 | SMLib (smlib-rs) | remus 2026.2.2 | keel 0.1 (f8b68bb) | brepkit 4.12.12 | vcad-kernel 0.10.0 | truck (32d7780) | monstertruck 0.4.3 | CGAL 6.2.1 corefinement | CGAL 6.2.1 Nef polyhedra | geogram 1.10.2 | Cherchi et al. (7bd6c26) | libigl 2.6.3 | SISL 4.7 (3eab298) | GoTools 5.0 (084589a) | SolveSpace (1afc496) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| C1 | 4.67 | **0.9×** (3.99) | 24× (113) | 4.6× (21.7) | 6.4× (30.1) | 30× (140) | **0.3×** (1.36) | 1.9× (8.65) | **1.0×** (4.86) | 14× (63.2) | 2.8× (12.9) |  | **1.4×** (6.57) | 21× (97.9) | over 20 s | 12× (53.9) | 18× (83.2) | 415× (1,938) | 82× (383) | 5.4× (25.3) | 8.1× (37.8) | - | - | 29× (134) |
| C2 | 17.6 | **0.6×** (11.0) | **0.5×** (8.90) | 2.5× (43.7) | 2.4× (42.3) | 15× (267) | **0.4×** (7.03) | **1.0×** (17.0) | **0.5×** (9.34) | 5.9× (103) | 1.6× (28.2) |  | **0.7×** (13.1) | **1.0×** (18.4) | **0.7×** (12.9) | **1.5×** (25.9) | **0.2×** (4.12) | 8.3× (146) | **0.7×** (12.4) | **0.1×** (0.97) | **0.1×** (1.42) | - | - | 7.7× (136) |
| C3 | 8.60 | **0.5×** (4.15) | **0.8×** (7.20) | 3.6× (31.2) | 4.5× (38.3) | 21× (181) | **0.6×** (5.26) | 1.8× (15.5) | **1.0×** (8.90) | 14× (118) | 3.2× (27.3) |  | 1.5× (13.0) | 1.9× (16.8) | failed | failed | **0.4×** (3.87) | 14× (121) | **1.4×** (12.2) | wrong | **0.1×** (1.27) | - | - | 15× (133) |
| C4/N4/seq | 33.2 | **1.3×** (44.8) | 53× (1,752) | 11× (365) | 4.1× (135) | 23× (766) | over 20 s | **1.0×** (33.9) | **0.6×** (19.2) | 8.5× (283) | 15× (515) |  | 7.7× (256) | 23× (764) | over 20 s | over 45 s | 65× (2,162) | over 30 s | over 45 s | over 45 s | over 45 s | - | - | 39× (1,293) |
| C4/N4/multi | 33.2 | **1.3×** (44.8) | 53× (1,755) | 4.5× (151) | 4.3× (144) | 23× (758) | **1.1×** (36.5) | **1.1×** (35.0) | - | 9.5× (315) | 3.6× (120) |  | **0.6×** (21.3) | - | - | - | - | 878× (29,158) | 183× (6,089) | over 20 s | - | - | - | - |
| C4/N10/seq | 197 | **1.4×** (273) | 56× (10,948) | 13× (2,575) | 3.7× (726) | over 45 s | over 20 s | **1.0×** (192) | over 20 s | 7.7× (1,516) | 82× (16,105) |  | 44× (8,678) | over 45 s | failed | failed | over 45 s | over 45 s | over 45 s | over 45 s | over 45 s | - | - | over 45 s |
| C4/N10/multi | 197 | **1.4×** (273) | 55× (10,948) | 4.8× (946) | 4.3× (841) | 20× (3,950) | over 20 s | over 20 s | - | 8.7× (1,725) | 3.0× (593) |  | **0.9×** (172) | - | - | - | - | over 45 s | - | - | - | - | - | - |
| C4/N32/seq | 1,994 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C4/N32/multi | 1,991 | **1.4×** (2,787) |  |  |  |  |  |  |  |  |  |  | **0.9×** (1,868) |  |  |  |  |  |  |  |  |  |  |  |
| C5 | 57.7 | 5.2× (299) |  |  |  |  |  |  |  |  |  |  | 6.8× (394) |  |  |  |  |  |  |  |  |  |  |  |
| C6/common | 10.5 | 1.6× (16.4) | 10× (108) | **1.4×** (14.7) | 13× (135) | 22× (232) | **1.0×** (10.4) | **0.8×** (8.16) | **0.4×** (4.53) | 14× (152) | **1.3×** (13.6) |  | **0.3×** (3.29) | 11× (116) | failed | failed | 16× (171) | 312× (3,286) | 72× (758) | 4.3× (45.6) | 6.5× (68.3) | - | - | 12× (127) |
| C6/fuse | 11.0 | 1.5× (17.1) | 29× (325) | 3.1× (34.2) | 13× (148) | 24× (262) | **1.0×** (10.6) | **0.8×** (8.81) | **0.4×** (4.82) | 20× (219) | 2.3× (25.7) |  | **0.6×** (6.57) | wrong | failed | failed | 23× (256) | 439× (4,847) | 69× (758) | 6.4× (70.4) | 9.6× (105) | - | - | 13× (141) |
| C7 | 23.1 | **1.2×** (28.0) | 16× (370) | 15× (352) | 8.9× (205) | 12× (268) | **0.7×** (17.2) | 2.1× (48.1) | 8.7× (201) | 10× (237) | **0.9×** (21.2) |  | **0.7×** (17.0) | 39× (903) | failed | 3.0× (70.2) | 8.3× (191) | 190× (4,391) | 25× (586) | 2.6× (59.6) | 3.9× (89.3) | - | - | 6.1× (141) |
| C8/sphere-box | 8.23 | **0.8×** (6.30) | 187× (1,541) | 2.2× (18.4) | 2.4× (20.1) | 39× (324) | **0.2×** (1.50) | **0.8×** (6.21) | **0.4×** (3.25) | 5.2× (43.0) | 3.5× (28.5) |  | **0.8×** (6.22) | wrong | failed | failed | 157× (1,290) | 5,871× (48,348) | 340× (2,802) | 42× (346) | 63× (519) | - | - | 20× (163) |
| C8/sphere+sphere | 5.21 | 2.0× (10.2) | 548× (2,859) | 2.8× (14.3) | 1.9× (10.1) | 38× (199) | 1.6× (8.40) | **1.2×** (6.02) | **0.5×** (2.42) | over 20 s | **1.2×** (6.38) |  | **0.1×** (0.77) | 2.8× (14.5) | failed | failed | 415× (2,162) | over 30 s | 976× (5,089) | wrong | 197× (1,026) | - | - | 28× (146) |
| C8/cone-cylinder | 12.2 | 2.6× (32.1) | 19× (235) | 19× (235) | 14× (169) | 19× (238) | over 20 s | 4.6× (56.1) | 8.4× (102) | 16× (199) | 5.6× (69.0) |  | **1.2×** (14.8) | 72× (878) | failed | 6.4× (78.8) | 10× (128) | 310× (3,795) | 44× (540) | 3.4× (41.3) | 5.1× (61.9) | - | - | 13× (155) |
| C8/torus-box | 6.76 | **0.4×** (2.58) | 779× (5,265) | 1.7× (11.2) | 2.0× (13.4) | 24× (165) | **0.2×** (1.50) | **0.4×** (2.94) | **0.4×** (2.43) | over 20 s | 2.0× (13.4) |  | **0.2×** (1.18) | wrong | failed | failed | 312× (2,107) | 12,496× (84,437) | 756× (5,108) | 89× (602) | 134× (903) | - | - | 35× (233) |
| C8/torus*cylinder | 35.4 | **1.0×** (36.7) | 9.4× (332) | 7.1× (250) | 6.3× (224) | 17× (612) | **0.6×** (22.3) | 1.8× (64.3) | 4.7× (167) | 6.0× (214) | 2.3× (80.3) |  | **0.3×** (10.8) | wrong | failed | failed | 5.3× (186) | 179× (6,347) | 173× (6,133) | 1.6× (56.0) | 2.4× (83.8) | - | - | 6.1× (216) |
| C9/L1/seq | 45.9 | **1.2×** (55.8) | **0.5×** (21.1) | 4.5× (208) | 2.0× (93.1) | 15× (695) | **1.0×** (47.3) | **1.0×** (45.8) | **0.6×** (28.0) | 6.0× (275) | 2.8× (127) |  | **1.2×** (56.4) | 3.1× (143) | failed | failed | over 45 s | 7.5× (344) | **0.7×** (34.2) | failed | **0.2×** (7.84) | - | - | 8.4× (386) |
| C9/L1/multi | 45.9 | **1.2×** (54.8) | **0.5×** (21.1) | 4.5× (208) | 2.0× (92.9) | 15× (680) | **0.9×** (39.3) | **0.8×** (34.9) | - | 5.2× (241) | 4.6× (212) |  | **1.0×** (47.4) | - | - | - | - | 7.4× (339) | **1.2×** (55.0) | **0.1×** (4.18) | - | - | - | - |
| C9/L2/seq | 682 | **1.3×** (864) | **0.4×** (268) | 4.6× (3,116) | 2.1× (1,435) | 15× (10,117) | **1.4×** (969) | **0.8×** (522) | **0.4×** (280) | 5.2× (3,580) | 23× (15,398) |  | 7.5× (5,128) | 7.1× (4,866) | failed | failed | over 45 s | 6.8× (4,613) | **0.4×** (241) | failed | **0.3×** (184) | - | - | 6.8× (4,628) |
| C9/L2/multi | 674 | **1.3×** (843) | **0.4×** (274) | 4.0× (2,684) | 2.1× (1,405) | 15× (10,012) | **0.9×** (624) | **0.7×** (482) | - | wrong | 4.8× (3,252) |  | **1.3×** (907) | - | - | - | - | 6.8× (4,577) | **1.3×** (863) | **0.1×** (64.5) | - | - | - | - |
| C9/L3/seq | 11,836 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C9/L3/multi | 11,617 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C10/tangent-hole | 10.1 | **0.9×** (8.99) | 11× (113) | 7.5× (75.0) | 4.4× (43.8) | 19× (195) | failed | **1.3×** (12.9) | - | 8.6× (86.9) | failed |  | **0.8×** (8.14) | wrong | failed | failed | failed | 192× (1,933) | 38× (382) | 2.5× (25.2) | 3.7× (37.7) | - | - | 14× (139) |
| C10/tangent-boss | 8.63 | **0.5×** (4.27) | 13× (112) | 3.1× (26.5) | 3.3× (28.6) | 20× (172) | **0.2×** (1.54) | **1.3×** (11.5) | **0.8×** (7.15) | 10× (87.9) | 2.8× (24.3) |  | **0.8×** (6.63) | wrong | failed | failed | 4.5× (38.5) | 132× (1,142) | 15× (129) | wrong | 2.2× (19.1) | - | - | 16× (135) |
| C10/cyl+cyl-tangent | 4.86 | **0.8×** (3.67) | 45× (217) | 8.0× (39.1) | 4.0× (19.6) | 59× (288) | **0.0×** (0.15) | **1.4×** (6.82) | **0.8×** (3.94) | 12× (57.3) | 1.7× (8.09) |  | 2.1× (10.0) | 34× (163) | failed | failed | 17× (83.2) | 375× (1,824) | 33× (162) | 5.1× (24.8) | 7.6× (37.1) | - | - | 29× (141) |
| C10/cyl-cyl-inner-tangent | 7.47 | **0.4×** (3.03) | 29× (216) | 5.3× (39.5) | 3.4× (25.6) | 16× (118) | failed | **0.5×** (3.78) | - | 4.7× (35.3) | failed |  | wrong | wrong | failed | failed | failed | 345× (2,578) | 79× (592) | 6.6× (49.1) | 9.8× (73.5) | - | - | failed |
| C10/coincident-wall | 3.64 | **1.3×** (4.59) | 31× (114) | 7.8× (28.2) | 7.5× (27.4) | 50× (182) | **0.5×** (1.98) | 4.1× (15.0) | 2.0× (7.22) | 17× (61.1) | 4.3× (15.8) |  | 2.9× (10.7) | 44× (158) | failed | failed | 47× (171) | 403× (1,465) | 156× (568) | 321× (1,168) | 21× (76.2) | - | - | 57× (207) |
| C10/same-hole-again | 0.54 | 0.18 | 210× (113) | 26× (14.0) | 44× (23.6) | 296× (160) | 0.18 | 19× (9.97) | 9.0× (4.86) | 118× (63.7) | 26× (13.8) |  | 14× (7.52) | 144× (77.5) | failed | failed | 231× (124) | 2,571× (1,386) | 709× (382) | over 20 s | 104× (56.0) | - | - | failed |
| C11/fillet-box12 | no function | 55.2 | - | 108 | 94.5 | 544 | 40.4 | 30.5 | wrong | 489 | 40.3 |  | 72.1 | 15.2 | - | - | - | - | - | - | - | - | - | - |
| C11/bracket-fillet1 | no function | 15.3 | - | 66.8 | 60.8 | 659 | 9.55 | 32.0 | 18.3 | 202 | 42.9 |  | 44.6 | - | - | - | - | - | - | - | - | - | - | - |
| C11/bracket-fillet2 | no function | 35.0 | - | 121 | 59.9 | 574 | 21.3 | failed | failed | 329 | wrong |  | 69.7 | - | - | - | - | - | - | - | - | - | - | - |
| C11/chamfer-box12 | no function | 44.1 | - | 177 | wrong | 260 | 38.7 | - | 17.4 | 351 | 46.3 |  | failed | 15.5 | - | - | - | - | - | - | - | - | - | - |
| C12 | no function | 15.8 | - | 31.2 | 44.0 | 132 | 2.53 | 58.2 | 8.89 | 137 | 22.9 |  | 7.80 | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab-box | 14.4 | 2.1× (30.2) | - | - | - | - | over 20 s | - | - | - | - |  | 32× (467) | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab-slab | 32.1 | **1.5×** (47.5) | - | - | - | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab+slab | 49.8 | **1.0×** (48.2) | - | - | - | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab*slab | 29.9 | 1.6× (46.9) | - | - | - | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C14/gap/1e-9 | 6.75 | **0.2×** (1.29) | **1.1×** (7.20) | 4.4× (29.8) | 6.0× (40.5) | 29× (194) | **0.8×** (5.32) | 2.2× (15.1) | **1.3×** (8.89) | 13× (86.2) | 4.0× (27.2) |  | 1.9× (12.8) | 2.7× (18.3) | **1.2×** (7.98) | 2.4× (16.3) | **0.5×** (3.06) | 19× (125) | **1.4×** (9.59) | **0.1×** (0.73) | **0.2×** (1.03) | - | - | 20× (138) |
| C14/overlap/1e-9 | 6.75 | **0.2×** (1.29) | **1.1×** (7.20) | 4.4× (29.7) | 5.8× (39.4) | 29× (194) | **0.9×** (5.87) | 2.2× (15.1) | **1.3×** (8.89) | 13× (86.2) | 4.0× (27.2) |  | 1.9× (12.5) | 2.7× (18.3) | failed | 3.1× (20.6) | **0.6×** (4.12) | 25× (166) | 2.1× (14.2) | **0.2×** (1.06) | **0.2×** (1.55) | - | - | 20× (138) |
| C14/step/1e-9 | 6.63 | 1.8× (11.9) | **0.6×** (3.81) | 2.7× (17.6) | 4.9× (32.6) | 28× (185) | **1.0×** (6.42) | 2.5× (16.4) | **1.3×** (8.86) | 6.5× (43.5) | 4.1× (27.4) |  | **1.4×** (9.38) | 1.5× (10.2) | failed | over 45 s | **0.6×** (4.21) | 30× (200) | 2.7× (17.6) | **0.2×** (1.21) | **0.3×** (1.79) | - | - | 23× (155) |
| C14/gap/1e-7 | 6.75 | **0.2×** (1.29) | **1.1×** (7.20) | 8.0× (54.1) | 5.8× (39.4) | 29× (194) | failed | 2.4× (15.9) | **1.3×** (8.89) | 13× (86.2) | 4.0× (27.2) |  | **1.2×** (7.93) | 2.7× (18.3) | **1.2×** (7.98) | 2.4× (16.3) | **0.5×** (3.06) | 18× (123) | **1.4×** (9.59) | **0.1×** (0.73) | **0.2×** (1.03) | - | - | 21× (141) |
| C14/overlap/1e-7 | 6.75 | **0.2×** (1.29) | **1.1×** (7.20) | 8.0× (54.2) | 5.8× (39.4) | 29× (194) | **0.9×** (5.87) | 2.3× (15.4) | **1.3×** (8.89) | 13× (86.2) | 4.0× (27.2) |  | **1.3×** (8.81) | 2.7× (18.3) | failed | 3.1× (20.6) | **0.6×** (4.12) | 26× (176) | 2.1× (14.2) | **0.2×** (1.06) | **0.2×** (1.55) | - | - | 20× (138) |
| C14/step/1e-7 | 6.64 | 1.8× (11.9) | **0.6×** (3.81) | 3.5× (23.5) | 5.0× (33.4) | 29× (190) | failed | 2.6× (17.2) | **1.3×** (8.86) | 8.0× (53.4) | failed |  | **1.5×** (9.86) | 1.5× (10.2) | failed | over 45 s | **0.8×** (5.33) | 32× (215) | 2.9× (19.6) | **0.2×** (1.35) | **0.3×** (2.00) | - | - | 23× (155) |
| C14/gap/1e-5 | 6.24 | **0.0×** (0.22) | **1.0×** (6.45) | 4.1× (25.4) | 6.2× (38.6) | 33× (206) | **0.0×** (0.22) | 2.4× (15.1) | failed | 19× (121) | 4.4× (27.2) |  | 2.2× (13.5) | 1.7× (10.4) | **1.3×** (7.98) | 2.6× (16.3) | **0.5×** (3.07) | 20× (125) | 1.5× (9.59) | **0.1×** (0.73) | **0.2×** (1.03) | - | - | 19× (121) |
| C14/overlap/1e-5 | 10.4 | **0.8×** (7.91) | **0.7×** (7.20) | 3.7× (38.9) | 5.9× (61.2) | 19× (194) | **0.6×** (6.41) | **1.4×** (15.1) | **0.9×** (8.89) | 8.3× (86.2) | 2.6× (27.2) |  | **1.3×** (13.5) | 1.8× (18.4) | **1.2×** (12.5) | 2.0× (20.7) | **0.4×** (4.12) | 17× (175) | **1.4×** (14.2) | **0.1×** (1.06) | **0.1×** (1.55) | - | - | 13× (138) |
| C14/step/1e-5 | 9.16 | **1.5×** (13.5) | **0.6×** (5.50) | 3.4× (31.5) | 4.3× (39.8) | 21× (190) | **1.3×** (11.5) | 1.8× (16.9) | failed | 5.7× (52.1) | 18× (168) |  | 7.2× (65.6) | **1.3×** (11.6) | failed | over 45 s | **0.6×** (5.33) | 24× (216) | 2.1× (19.6) | **0.1×** (1.35) | **0.2×** (2.00) | - | - | failed |
| C14/gap/1e-3 | 6.23 | **0.0×** (0.22) | **1.0×** (6.45) | 4.1× (25.4) | 6.2× (38.6) | 33× (208) | **0.4×** (2.30) | 2.6× (16.0) | **1.4×** (8.86) | 19× (121) | 4.4× (27.2) |  | 2.1× (13.2) | 1.7× (10.4) | **1.3×** (7.98) | 2.6× (16.3) | **0.5×** (3.06) | 20× (124) | 1.5× (9.59) | **0.1×** (0.73) | **0.2×** (1.03) | - | - | 19× (118) |
| C14/overlap/1e-3 | 10.4 | **0.8×** (7.91) | **0.7×** (7.20) | 3.7× (39.0) | 5.9× (61.2) | 18× (192) | **0.6×** (6.41) | **1.5×** (15.1) | **0.9×** (8.89) | 8.2× (85.6) | 2.6× (27.2) |  | **1.2×** (12.2) | 1.8× (18.4) | **1.3×** (13.4) | 2.0× (20.7) | **0.4×** (4.12) | 17× (176) | **1.4×** (14.2) | **0.1×** (1.06) | **0.1×** (1.55) | - | - | 13× (138) |
| C14/step/1e-3 | 9.15 | **1.5×** (13.5) | **0.6×** (5.50) | 3.4× (31.5) | 4.4× (40.2) | 28× (255) | **1.3×** (11.5) | 1.9× (17.0) | **1.0×** (9.30) | 6.7× (61.1) | 3.0× (27.5) |  | **1.1×** (10.1) | 1.8× (16.8) | failed | failed | **0.6×** (5.72) | 24× (223) | 2.2× (19.7) | **0.2×** (1.45) | **0.2×** (2.15) | - | - | 16× (150) |
| C15/plate32 | 3,884 | **0.0×** (0.000) |  |  |  |  |  |  |  |  |  |  | **1.0×** (3,883) |  |  |  |  |  |  |  |  |  |  |  |
| C15/ball | 202 | **0.0×** (0.008) | - | 1.6× (320) | **1.0×** (202) | 2.8× (562) | **1.0×** (208) | 1.6× (320) | **0.7×** (152) | wrong | 3.9× (783) |  | 4.1× (822) | - | failed | failed | - | - | - | - | - | - | - | - |
| C15/ring | 292 | **0.0×** (0.008) | - | **1.1×** (315) | **1.2×** (342) | 2.2× (652) | **0.8×** (231) | **1.1×** (328) | **1.1×** (318) | wrong | 2.7× (792) |  | 3.0× (889) | - | failed | failed | - | - | - | - | - | - | - | - |
| C15/slab | 221 | **0.0×** (0.008) | - | - | - | - | - | - | - | - | - |  | 4.3× (957) | - | - | - | - | - | - | - | - | - | - | - |
| C15/rounded-block | no function | 0.008 | - | 84.0 | 90.8 | 1,132 | 81.0 | 98.3 | 592 | wrong | 212 |  | 209 | - | - | - | - | - | - | - | - | - | - | - |
| C15/bracket | no function | 0.008 | - | 44.2 | 74.9 | 413 | 39.6 | failed | failed | wrong | 186 |  | 117 | - | - | - | - | - | - | - | - | - | - | - |
| C16/mass/plate32 | 0.20 | 0.000 |  |  |  |  |  |  |  |  |  |  | 0.000 |  |  |  |  |  |  |  |  |  |  |  |
| C16/mass/bracket | no function | 0.008 | - | 0.000 | 0.63 | 2.17 | 0.000 | failed | failed | 0.000 | wrong |  | 0.000 | - | - | - | - | - | - | - | - | - | - | - |
| C16/points/plate10 | 0.23 | over 55 s |  |  |  |  |  |  |  |  |  |  | 0.000 |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/plate10 | 0.20 | over 55 s |  |  |  |  |  |  |  |  |  |  | 0.000 |  |  |  |  |  |  |  |  |  |  |  |
| C16/points/ring | 0.20 | 0.000 |  |  |  |  |  |  |  |  |  |  | 0.000 |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/ring | 0.24 | 0.000 |  |  |  |  |  |  |  |  |  |  | 0.000 |  |  |  |  |  |  |  |  |  |  |  |
| C16/points/bracket | no function | 37.0 |  |  |  |  |  |  |  |  |  |  | 0.000 |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/bracket | no function |  |  |  |  |  |  |  |  |  |  |  | 0.000 |  |  |  |  |  |  |  |  |  |  |  |
| C17/export | 0.30 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C17/import | 3,675 |  |  |  |  |  |  |  |  |  |  |  | **0.4×** (1,331) |  |  |  |  |  |  |  |  |  |  |  |
| C19/boxes | 0.20 | 0.008 | 0.008 | 0.000 | - | - | 0.000 | - | - | - | - |  | 0.000 | - | - | - | - | - | - | - | - | - | - | - |
| C19/boxes/again | 0.20 | 0.008 | 0.008 | 0.000 | - | - | 0.000 | - | - | - | - |  | 0.000 | - | - | - | - | - | - | - | - | - | - | - |
| C19/rods | 0.20 | 0.008 | 0.000 | 0.000 | - | - | 0.000 | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/rods/again | 0.20 | 0.008 | 0.000 | 0.000 | - | - | 0.000 | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/rings | 0.20 | 0.008 | over 40 s | 0.000 | - | - | 0.000 | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/rings/again | 0.20 | 0.000 | over 40 s | 0.000 | - | - | 0.000 | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/cone-ring | 0.20 | 0.008 | 0.000 | 0.000 | - | - | 0.000 | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/cone-ring/again | 0.20 | 0.008 | 0.000 | 0.000 | - | - | 0.000 | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ball | 0.21 | 0.008 | - | - | - | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ball/again | 0.20 | 0.000 | - | - | - | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ring | 0.21 | 0.008 | - | - | - | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ring/again | 0.21 | 0.008 | - | - | - | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-slab | 0.21 | 0.000 | - | - | - | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-slab/again | 0.20 | 0.000 | - | - | - | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C19/plate10-pin | 0.34 | 0.008 | 0.000 | 0.000 | - | - | over 20 s | - | - | - | - |  | wrong | - | - | - | - | over 45 s | - | - | - | - | - | - |
| C19/plate10-pin/again | 0.34 | 0.008 | 0.000 | 0.000 | - | - | over 20 s | - | - | - | - |  | wrong | - | - | - | - | over 45 s | - | - | - | - | - | - |
| C19/plate10-plate10 | 0.35 |  |  |  |  |  |  |  |  |  |  |  | 0.000 |  |  |  |  |  |  |  |  |  |  |  |
| C19/plate10-plate10/again | 0.35 | 0.000 | over 40 s | over 20 s | - | - | over 20 s | - | - | - | - |  | 0.000 | - | - | - | - | over 45 s | - | - | - | - | - | - |
| C19/random | 0.44 |  |  |  |  |  |  |  |  |  |  |  | wrong |  |  |  |  |  |  |  |  |  |  |  |
| C20/assembly1000 | 13.7 |  |  |  |  |  |  |  |  |  |  |  | - |  |  |  |  |  |  |  |  |  |  |  |
| C21/block-hole | 0.20 | not checked | - | 0.11 | 0.63 | - | 5.2× (1.06) | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C21/torus | 0.20 | not checked | - | 0.000 | 0.63 | - | 266× (54.1) | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C21/plate32 | 0.20 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C21/plate32-across | 0.20 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C21/menger2 | 0.52 | not checked | - | 32× (16.4) | 42× (21.5) | - | 98× (50.6) | - | - | - | - |  | 55× (28.3) | - | - | - | - | - | - | - | - | - | - | - |
| C21/slab | 0.20 | not checked | - | - | - | - | - | - | - | - | - |  | 632× (128) | - | - | - | - | - | - | - | - | - | - | - |
| C22/block-hole | 22.8 | **0.7×** (14.9) | 10.0× (227) | 2.8× (63.5) | 3.3× (74.7) | 7.1× (161) | **0.4×** (7.99) | - | - | - | - |  | **0.9×** (20.5) | - | - | - | - | - | - | - | - | - | - | - |
| C22/torus | 36.3 | **1.0×** (37.6) | 201× (7,273) | 17× (628) | 9.8× (357) | 10.0× (362) | 3.3× (119) | - | - | - | - |  | 2.2× (79.1) | - | - | - | - | - | - | - | - | - | - | - |
| C22/plate32 | 2,743 |  |  |  |  |  |  |  |  |  |  |  | 1.8× (4,982) |  |  |  |  |  |  |  |  |  |  |  |
| C22/plate32-across | 544 |  |  |  |  |  |  |  |  |  |  |  | **0.7×** (405) |  |  |  |  |  |  |  |  |  |  |  |
| C22/menger2 | 489 | **0.6×** (276) | **0.8×** (369) | 5.1× (2,513) |  | 15× (7,539) | **1.0×** (467) | - | - | - | - |  | 2.5× (1,209) | - | - | - | - | - | - | - | - | - | - | - |
| C22/slab | 46.5 | **1.0×** (44.8) | - | - |  | - | - | - | - | - | - |  | 6.0× (280) | - | - | - | - | - | - | - | - | - | - | - |
| C23/H50/build | 147 | **1.0×** (145) | 29× (4,179) | 7.7× (1,125) |  | over 45 s | over 20 s | **1.4×** (212) | over 20 s | 7.4× (1,086) | 55× (8,031) |  | 20× (2,910) | over 45 s | failed | failed | - | over 45 s | over 45 s | failed | over 45 s | - | - | 26× (3,822) |
| C23/H50/change | 137 | **1.0×** (134) | 31× (4,179) | 7.9× (1,081) |  | over 45 s | over 20 s | 1.5× (212) | over 20 s | 7.9× (1,086) | 60× (8,236) |  | 21× (2,907) | over 45 s | failed | failed | - | over 45 s | failed | failed | over 45 s | - | - | 28× (3,856) |
| C23/H100/build | 291 | **1.0×** (294) | 28× (8,256) | 8.0× (2,326) |  | over 45 s | over 20 s | **1.2×** (360) | over 20 s | 7.5× (2,189) | 86× (24,891) |  | 40× (11,574) | over 45 s | failed | failed | - | over 45 s | over 45 s | failed | over 45 s | - | - | over 20 s |
| C23/H100/change | 281 | **1.0×** (283) | 29× (8,249) | 8.1× (2,282) |  | over 45 s | over 20 s | **1.3×** (360) | over 20 s | over 20 s | 89× (25,156) |  | 41× (11,570) | over 45 s | failed | failed | - | over 45 s | failed | failed | over 45 s | - | - | over 20 s |
| C23/H200/build | 581 |  |  |  |  | over 45 s |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C23/H200/change | 572 |  |  |  |  | over 45 s |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C24/place | 131 |  |  |  |  |  |  |  |  |  |  |  | 146× (19,225) |  |  |  |  |  |  |  |  |  |  |  |
| C24/mass | 0.20 |  |  |  |  |  |  |  |  |  |  |  | 0.000 |  |  |  |  |  |  |  |  |  |  |  |
| C25/field-box | 15.4 | 2.6× (40.7) | - | 14× (218) |  | - | - | - | - | - | - |  | 26× (401) | - | - | - | - | - | - | - | - | - | - | - |
| C25/field-field | 38.4 | **1.5×** (55.8) | - | 12× (450) |  | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C25/field+field | 53.9 | **1.0×** (55.0) | - | 8.5× (455) |  | - | - | - | - | - | - |  | 83× (4,481) | - | - | - | - | - | - | - | - | - | - | - |
| C26/grid3 | 13.7 | 5.7× (77.7) | 1.8× (24.5) | 2.2× (30.5) |  | 117× (1,603) | 21× (291) | 3.6× (49.5) | - | 5.4× (74.5) | - |  | 10× (141) | - | - | - | - | 5.7× (77.5) | 3.1× (42.1) | **0.2×** (2.58) | - | - | - | - |
| C26/grid7x4x4 | failed | 208 | 75.7 | 33.2 |  | 6,203 | over 20 s | 168 | - | 74.5 | - |  | 12.2 | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C26/grid6 | 11.1 | 28× (312) | 11× (122) | 3.5× (39.3) |  | 1,108× (12,340) | over 20 s | 22× (247) | - | 6.7× (74.5) | - |  | over 30 s | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C26/grid10 | failed |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C26/wall6 | 36.3 | 4.9× (177) | 2.0× (73.2) | 3.6× (129) |  | 53× (1,909) | 6.8× (248) | 3.1× (111) | - | 15× (561) | - |  | **0.7×** (26.4) | - | - | - | - | 7.2× (261) | - | - | - | - | - | - |
| C26/wall20 | 108 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C27/read/bracket-5 | 20.4 | **1.1×** (23.1) | - | 3.3× (67.5) |  | 8.1× (165) | **1.0×** (20.7) | **0.5×** (10.2) | - | - | failed |  | **0.6×** (12.1) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/bracket-5 | 4.82 | **0.9×** (4.38) | - | 21× (101) |  | 45× (216) | **0.4×** (1.75) | 3.3× (16.1) | - | - | failed |  | 2.7× (13.0) | over 45 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/bracket-6 | 23.2 | **1.0×** (23.1) | - | 2.9× (67.5) |  | over 45 s | **0.9×** (21.6) | **0.4×** (10.2) | - | - | failed |  | **0.5×** (12.5) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/bracket-6 | 4.82 | **0.9×** (4.38) | - | 21× (101) |  | over 45 s | **0.4×** (1.75) | 3.3× (16.1) | - | - | failed |  | 2.2× (10.5) | over 45 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/wavy-5 | 105 | **0.7×** (78.5) | - | **1.3×** (139) |  | 3.3× (350) | over 20 s | **0.8×** (80.4) | - | - | failed |  | **0.5×** (57.1) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/wavy-5 | 12.2 | **1.1×** (13.6) | - | 15× (188) |  | 71× (862) | over 20 s | 3.2× (39.0) | - | - | failed |  | 108× (1,314) | over 45 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/wavy-6 | 105 | **0.7×** (78.5) | - | **1.3×** (139) |  | 3.4× (354) | over 20 s | **0.8×** (80.4) | - | - | failed |  | **0.6×** (59.0) | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/wavy-6 | 12.2 | **1.1×** (13.6) | - | 15× (187) |  | 70× (853) | over 20 s | 3.2× (39.0) | - | - | failed |  | 108× (1,314) | over 45 s | - | - | - | - | - | - | - | - | - | - |
| C28/crossing | 1.87 | 3.9× (7.33) | - | - |  | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |
| C28/roof | 1.81 | 6.1× (11.0) | - | - |  | - | - | - | - | - | - |  | wrong | - | - | - | - | - | - | - | - | - | - | - |

## Memory of a result once the solids that it came from are gone

The first column is Heartwood in kB. The others are factors, with kB in brackets.

| Case | Heartwood | OpenCASCADE 8.0.1 | Manifold 4.0.0 | springrep 2.6.1 | next.BREP 0.40.0 | SolidCraft 0.69.1 (solidcore) | arris 0.15.0 | cad-kernel 0.42.1 | anvil-brep 0.2.0 | SMLib (smlib-rs) | remus 2026.2.2 | keel 0.1 (f8b68bb) | brepkit 4.12.12 | vcad-kernel 0.10.0 | truck (32d7780) | monstertruck 0.4.3 | CGAL 6.2.1 corefinement | CGAL 6.2.1 Nef polyhedra | geogram 1.10.2 | Cherchi et al. (7bd6c26) | libigl 2.6.3 | SISL 4.7 (3eab298) | GoTools 5.0 (084589a) | SolveSpace (1afc496) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| C1 | 11.5 | **1.3×** (14.9) | 9.8× (113) |  | 2.6× (30.1) | 12× (138) |  |  |  |  | 2.9× (33.8) |  |  | 8.5× (97.8) | over 20 s | 4.7× (53.9) | 7.2× (83.2) | 187× (2,159) | 33× (383) | 2.2× (25.3) | 3.3× (37.8) | - | - | 12× (134) |
| C2 | 24.0 | **1.2×** (28.6) | **0.4×** (8.84) |  | 1.8× (42.3) | 11× (266) |  |  |  |  | 3.0× (71.5) |  |  | **0.8×** (18.4) |  | **1.1×** (25.9) | **0.2×** (4.12) | 7.3× (174) | **0.5×** (12.4) | **0.0×** (0.97) | **0.1×** (1.32) | - | - | 5.7× (136) |
| C3 | 15.4 | 1.6× (25.1) | **0.5×** (7.14) |  | 2.5× (38.3) | 12× (180) |  |  |  |  | 2.4× (36.4) |  |  | **1.1×** (16.8) | failed | failed | **0.3×** (3.87) | 9.5× (147) | **0.8×** (12.2) | wrong | **0.1×** (1.19) | - | - | 8.6× (133) |
| C4/N4/seq | 40.0 | **1.5×** (59.9) | 44× (1,752) |  | 3.4× (136) |  |  |  |  |  | 14× (543) |  |  | 19× (764) | over 20 s | over 45 s |  |  | over 45 s | over 45 s | over 45 s | - | - | 32× (1,293) |
| C4/N4/multi | 40.1 | **1.5×** (59.9) | 44× (1,755) |  | 3.6× (144) | 19× (761) |  |  | - |  | 4.0× (159) |  |  | - | - | - | - |  |  |  | - | - | - | - |
| C4/N10/seq | 203 |  | 54× (10,948) |  | 3.6× (726) | over 45 s | over 20 s |  | over 20 s |  | 102× (20,684) |  |  | over 45 s | failed | failed | over 45 s | over 45 s | over 45 s | over 45 s | over 45 s | - | - | over 45 s |
| C4/N10/multi | 204 | 1.5× (312) | 54× (10,948) |  | 4.0× (817) |  | over 20 s | over 20 s | - |  | 4.9× (991) |  |  | - | - | - | - | over 45 s | - | - | - | - | - | - |
| C4/N32/seq | 2,001 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C4/N32/multi | 1,997 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C5 | 1,999 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C6/common | 10.5 | 1.6× (17.0) | 10× (108) |  | 13× (134) | 22× (231) |  |  |  |  | **1.4×** (14.6) |  |  | 11× (116) | failed | failed | 16× (171) | 342× (3,591) | 72× (758) |  | 6.5× (68.3) | - | - | 12× (127) |
| C6/fuse | 15.7 | **1.4×** (22.5) | 21× (325) |  | 9.4× (148) | 17× (260) |  |  |  |  | 2.0× (32.0) |  |  | wrong | failed | failed | 16× (256) | 394× (6,179) | 48× (758) |  |  | - | - | 9.0× (141) |
| C7 | 27.8 | **1.2×** (33.4) | 13× (370) |  | 7.4× (205) | 9.8× (272) |  |  |  |  | **0.9×** (23.7) |  |  | 33× (903) |  | 2.5× (70.2) | 6.9× (191) | 202× (5,622) | 21× (586) | 2.1× (59.6) | 3.2× (88.0) | - | - | 5.1× (141) |
| C8/sphere-box | 8.31 | **1.0×** (8.31) | 186× (1,541) |  | 2.4× (20.1) | 42× (350) |  |  |  |  | 8.4× (70.0) |  |  | wrong | failed | failed | 155× (1,290) |  | 337× (2,802) | 42× (346) |  | - | - | 20× (163) |
| C8/sphere+sphere | 5.32 | 2.5× (13.5) | 538× (2,859) |  | 1.9× (10.1) | 34× (178) |  |  |  |  | 9.7× (51.7) |  |  | 2.7× (14.5) | failed | failed | 407× (2,162) |  |  | wrong |  | - | - | 28× (146) |
| C8/cone-cylinder | 14.4 | 2.4× (35.1) | 16× (235) |  | 12× (169) | 16× (235) | over 20 s |  |  |  | 5.8× (83.6) |  |  | 61× (878) |  | 5.5× (78.8) | 8.8× (128) | 331× (4,778) | 37× (540) | 2.9× (41.3) | 4.1× (59.7) | - | - | 11× (155) |
| C8/torus-box | 6.86 | **0.6×** (4.08) | 767× (5,265) |  | 2.0× (13.4) | 16× (113) |  |  |  |  | 3.9× (26.6) |  |  | wrong | failed | failed | 307× (2,107) |  |  | 88× (602) |  | - | - | 34× (233) |
| C8/torus*cylinder | 35.4 | **1.1×** (37.3) | 9.4× (332) |  | 6.3× (224) | 20× (705) |  |  |  |  | 2.3× (80.9) |  |  | wrong | failed | failed | 5.3× (186) |  |  | 1.6× (56.0) |  | - | - | 6.1× (216) |
| C9/L1/seq | 51.9 | **1.3×** (68.2) | **0.4×** (21.1) |  | 1.8× (93.0) | 13× (694) |  |  |  |  | 5.5× (286) |  |  | 2.8× (143) | failed | failed | over 45 s | 7.3× (377) | **0.7×** (34.2) | failed | **0.2×** (7.84) | - | - | 7.4× (386) |
| C9/L1/multi | 51.9 | **1.3×** (67.2) | **0.4×** (21.1) |  | 1.8× (93.1) | 13× (679) |  |  | - |  | 4.3× (224) |  |  | - | - | - | - | 7.3× (379) | **1.1×** (55.0) | **0.1×** (4.18) | - | - | - | - |
| C9/L2/seq | 688 | **1.3×** (902) | **0.4×** (268) |  | 2.1× (1,418) |  |  |  |  |  | 24× (16,477) |  |  | 7.1× (4,866) | failed | failed | over 45 s | 7.0× (4,788) |  | failed |  | - | - | 6.7× (4,628) |
| C9/L2/multi | 680 | **1.3×** (882) | **0.4×** (274) |  | 2.1× (1,418) |  |  |  | - |  | 4.8× (3,250) |  |  | - | - | - | - | 7.1× (4,805) | **1.3×** (863) | **0.1×** (64.5) | - | - | - | - |
| C9/L3/seq | 11,842 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C9/L3/multi | 11,623 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C10/tangent-hole | 13.3 | **1.4×** (18.6) | 8.5× (113) |  | 3.3× (43.8) | 15× (194) | failed |  | - |  | failed |  |  | wrong | failed | failed | failed | 161× (2,148) | 29× (382) | 1.9× (25.2) | 2.8× (37.7) | - | - | 10× (139) |
| C10/tangent-boss | 13.7 | **1.2×** (16.8) | 8.2× (112) |  | 2.1× (28.6) | 12× (170) |  |  |  |  | 2.3× (31.4) |  |  | wrong | failed | failed | 2.8× (38.5) | 116× (1,592) | 9.4× (129) | wrong | **1.4×** (19.1) | - | - | 9.8× (135) |
| C10/cyl+cyl-tangent | 9.78 | **0.9×** (9.22) | 22× (217) |  | 2.0× (19.6) | 29× (287) |  |  |  |  | **1.1×** (10.8) |  |  | 17× (163) | failed | failed | 8.5× (83.2) | 305× (2,985) |  | 2.5× (24.8) | 3.8× (37.1) | - | - | 14× (141) |
| C10/cyl-cyl-inner-tangent | 9.65 | **0.7×** (6.42) | 22× (216) |  | 2.8× (27.5) | 12× (118) | failed |  | - |  | failed |  |  | wrong | failed | failed | failed | 348× (3,359) | 61× (592) |  | 7.6× (73.6) | - | - | failed |
| C10/coincident-wall | 12.0 | 1.6× (19.3) | 9.4× (113) |  | 2.3× (27.3) | 15× (181) |  |  |  |  | 4.1× (49.7) |  |  | 13× (158) | failed | failed | 14× (171) | 182× (2,191) | 47× (568) |  | 6.3× (76.2) | - | - | 17× (207) |
| C10/same-hole-again | 13.6 | **1.1×** (15.6) | 8.3× (113) |  | 1.7× (23.6) | 12× (159) |  |  |  |  | 3.5× (47.0) |  |  | 5.7× (77.4) | failed | failed | 9.1× (124) | 129× (1,761) | 28× (382) |  |  | - | - | failed |
| C11/fillet-box12 | no function | 55.9 | - |  | 94.5 | 543 |  |  |  |  | 60.3 |  |  | 15.2 | - | - | - | - | - | - | - | - | - | - |
| C11/bracket-fillet1 | no function | 21.5 | - |  | 60.8 | 647 |  |  |  |  | 64.7 |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C11/bracket-fillet2 | no function | 42.9 | - |  | 59.8 | 572 |  | failed | failed |  | wrong |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C11/chamfer-box12 | no function | 44.8 | - |  | wrong | 259 |  | - |  |  | 51.0 |  | failed | 15.6 | - | - | - | - | - | - | - | - | - | - |
| C12 | no function | 26.8 | - |  | 44.0 | 133 |  |  |  |  | 30.3 |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab-box | 95.7 | **0.5×** (50.8) | - | - | - | - | over 20 s | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab-slab | 156 | **0.4×** (67.4) | - | - | - | - | - | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab+slab | 232 | **0.3×** (79.6) | - | - | - | - | - | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C13/slab*slab | 114 | **0.5×** (55.1) | - | - | - | - | - | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C14/gap/1e-9 | 20.2 | **1.2×** (23.9) | **0.4×** (7.14) |  | 2.0× (40.5) | 9.6× (193) |  |  |  |  | 1.8× (36.3) |  |  | **0.9×** (18.3) |  | **0.8×** (16.3) | **0.2×** (3.06) | 9.4× (190) | **0.5×** (9.59) | **0.0×** (0.73) | **0.0×** (0.96) | - | - | 6.8× (138) |
| C14/overlap/1e-9 | 20.2 | **1.2×** (23.9) | **0.4×** (7.14) |  | 2.0× (39.4) | 9.6× (193) |  |  |  |  | 1.8× (36.3) |  |  | **0.9×** (18.3) | failed | **1.0×** (20.6) | **0.2×** (4.12) | 11× (225) | **0.7×** (14.2) | **0.1×** (1.06) | **0.1×** (1.12) | - | - | 6.8× (138) |
| C14/step/1e-9 | 10.1 | 2.8× (28.5) | **0.4×** (3.75) |  | 3.2× (32.7) | 18× (184) |  |  |  |  | 3.6× (36.5) |  |  | **1.0×** (10.2) | failed | over 45 s | **0.4×** (4.21) | 26× (264) | 1.8× (17.6) | **0.1×** (1.21) | **0.2×** (1.57) | - | - | 15× (155) |
| C14/gap/1e-7 | 20.2 | **1.2×** (23.9) | **0.4×** (7.14) |  | 2.0× (39.4) | 9.6× (193) | failed |  |  |  | 1.8× (36.3) |  |  | **0.9×** (18.3) |  | **0.8×** (16.3) | **0.2×** (3.06) | 9.4× (189) | **0.5×** (9.59) | **0.0×** (0.73) | **0.0×** (0.96) | - | - | 7.0× (141) |
| C14/overlap/1e-7 | 20.2 | **1.2×** (23.9) | **0.4×** (7.14) |  | 2.0× (39.4) | 9.6× (193) |  |  |  |  | 1.8× (36.3) |  |  | **0.9×** (18.3) | failed | **1.0×** (20.6) | **0.2×** (4.12) | 12× (236) | **0.7×** (14.2) | **0.1×** (1.06) | **0.1×** (1.22) | - | - | 6.8× (138) |
| C14/step/1e-7 | 10.1 | 2.8× (28.5) | **0.4×** (3.75) |  | 3.3× (33.4) | 19× (189) | failed |  |  |  | failed |  |  | **1.0×** (10.2) | failed | over 45 s | **0.5×** (5.33) | 28× (281) | 1.9× (19.6) | **0.1×** (1.35) | **0.2×** (1.75) | - | - | 15× (155) |
| C14/gap/1e-5 | 20.8 | **1.1×** (23.6) | **0.3×** (6.39) |  | 1.9× (38.6) | 9.8× (205) |  |  | failed |  | 1.7× (36.3) |  |  | **0.5×** (10.4) |  | **0.8×** (16.3) | **0.1×** (3.06) | 9.2× (192) | **0.5×** (9.59) | **0.0×** (0.73) | **0.0×** (0.96) | - | - | 5.8× (121) |
| C14/overlap/1e-5 | 20.2 | **1.2×** (23.5) | **0.4×** (7.14) |  | 3.0× (61.3) | 9.6× (193) |  |  |  |  | 1.8× (36.3) |  |  | **0.9×** (18.4) |  | **1.0×** (20.7) | **0.2×** (4.12) | 12× (236) | **0.7×** (14.2) | **0.1×** (1.06) | **0.1×** (1.22) | - | - | 6.8× (138) |
| C14/step/1e-5 | 13.7 | 2.1× (29.3) | **0.4×** (5.44) |  | 2.9× (39.8) | 14× (189) |  |  | failed |  | 13× (183) |  |  | **0.8×** (11.6) | failed | over 45 s | **0.4×** (5.33) | 21× (282) | **1.4×** (19.6) | **0.1×** (1.35) | **0.1×** (1.75) | - | - | failed |
| C14/gap/1e-3 | 20.8 | **1.1×** (23.6) | **0.3×** (6.39) |  | 1.9× (38.6) | 10.0× (207) |  |  |  |  | 1.7× (36.3) |  |  | **0.5×** (10.4) |  | **0.8×** (16.3) | **0.1×** (3.06) | 9.1× (190) | **0.5×** (9.59) | **0.0×** (0.73) | **0.0×** (0.96) | - | - | 5.7× (118) |
| C14/overlap/1e-3 | 20.2 | **1.2×** (23.5) | **0.4×** (7.14) |  | 3.0× (61.3) | 9.5× (191) |  |  |  |  | 1.8× (36.3) |  |  | **0.9×** (18.4) |  | **1.0×** (20.7) | **0.2×** (4.12) | 12× (237) | **0.7×** (14.2) | **0.1×** (1.06) | **0.1×** (1.34) | - | - | 6.8× (138) |
| C14/step/1e-3 | 13.7 | 2.1× (29.3) | **0.4×** (5.44) |  | 2.9× (40.2) | 19× (254) |  |  |  |  | 5.3× (72.2) |  |  | **1.2×** (16.8) | failed | failed | **0.4×** (5.72) | 21× (291) | **1.4×** (19.7) | **0.1×** (1.45) | **0.1×** (1.85) | - | - | 11× (150) |
| C15/plate32 | 3,884 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C15/ball | 202 | 1.5× (306) | - |  | **1.0×** (202) |  |  |  |  |  | 4.2× (849) |  |  | - | failed | failed | - | - | - | - | - | - | - | - |
| C15/ring | 292 | **1.1×** (321) | - |  | **1.2×** (343) | 1.8× (518) |  |  |  |  | 2.8× (820) |  |  | - | failed | failed | - | - | - | - | - | - | - | - |
| C15/slab | 221 | 1.8× (405) | - | - | - | - | - | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C15/rounded-block | no function | 219 | - |  | 90.8 |  |  |  |  |  | 260 |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C15/bracket | no function | 152 | - |  | 74.9 | 412 |  | failed | failed |  | 283 |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C16/mass/plate32 | 0.30 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C16/mass/bracket | no function | 0.000 | - |  | 0.63 | 2.10 |  | failed | failed |  | wrong |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C16/points/plate10 | 0.20 | over 55 s |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/plate10 | 0.30 | over 55 s |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C16/points/ring | 0.20 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/ring | 0.26 | 0.000 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C16/points/bracket | no function |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C16/rays/bracket | no function |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C17/export | 0.26 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C17/import | 3,675 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C19/boxes | 0.20 | 0.008 | 0.008 |  | - | - |  | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C19/boxes/again | 0.20 | 0.008 | 0.008 |  | - | - |  | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C19/rods | 0.20 | 0.008 | 0.000 |  | - | - |  | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C19/rods/again | 0.20 | 0.008 | 0.000 |  | - | - |  | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C19/rings | 0.20 | 0.008 | over 40 s |  | - | - |  | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C19/rings/again | 0.20 | 0.000 | over 40 s |  | - | - |  | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C19/cone-ring | 0.20 | 0.008 |  |  | - | - |  | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C19/cone-ring/again | 0.21 | 0.000 |  |  | - | - |  | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ball | 0.20 | 0.008 | - | - | - | - | - | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ball/again | 0.20 | 0.000 | - | - | - | - | - | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ring | 0.20 | 0.008 | - | - | - | - | - | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-ring/again | 0.20 | 0.008 | - | - | - | - | - | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-slab | 0.20 | 0.000 | - | - | - | - | - | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C19/slab-slab/again | 0.24 | 0.000 | - | - | - | - | - | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C19/plate10-pin | 0.30 | 0.000 |  |  | - | - | over 20 s | - | - | - | - |  |  | - | - | - | - | over 45 s | - | - | - | - | - | - |
| C19/plate10-pin/again | 0.30 | 0.000 |  |  | - | - | over 20 s | - | - | - | - |  |  | - | - | - | - | over 45 s | - | - | - | - | - | - |
| C19/plate10-plate10 | 0.21 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C19/plate10-plate10/again | 0.20 |  | over 40 s |  | - | - | over 20 s | - | - | - | - |  |  | - | - | - | - | over 45 s | - | - | - | - | - | - |
| C19/random | 0.20 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C20/assembly1000 | 0.16 |  |  |  |  |  |  |  |  |  |  |  | - |  |  |  |  |  |  |  |  |  |  |  |
| C21/block-hole | 0.20 | not checked | - |  | 0.63 | - |  | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C21/torus | 0.20 | not checked | - |  | 0.63 | - |  | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C21/plate32 | 0.26 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C21/plate32-across | 0.24 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C21/menger2 | 0.21 | not checked | - |  | 214× (44.6) | - |  | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C21/slab | 0.20 | not checked | - | - | - | - | - | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C22/block-hole | 28.3 | **0.9×** (25.2) | 8.0× (227) |  | 2.6× (74.7) | 5.7× (161) |  | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C22/torus | 36.4 | **1.1×** (38.3) | 200× (7,273) |  | 9.8× (357) | 13× (457) |  | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C22/plate32 | 5,391 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C22/plate32-across | 2,747 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C22/menger2 | 948 | **1.1×** (1,047) | **0.4×** (368) |  |  |  |  | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C22/slab | 126 | **0.5×** (58.7) | - | - |  | - | - | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C23/H50/build | 191 | **1.4×** (276) |  |  |  | over 45 s | over 20 s |  |  |  | 49× (9,263) |  |  | over 45 s | failed | failed | - | over 45 s | over 45 s | failed | over 45 s | - | - |  |
| C23/H50/change | 191 | **1.4×** (276) |  |  |  | over 45 s | over 20 s |  |  |  | 34× (6,564) |  |  | over 45 s | failed | failed | - | over 45 s | failed | failed | over 45 s | - | - |  |
| C23/H100/build | 372 |  |  |  |  | over 45 s | over 20 s |  | over 20 s |  | 68× (25,258) |  |  | over 45 s | failed | failed | - | over 45 s | over 45 s | failed | over 45 s | - | - |  |
| C23/H100/change | 372 |  |  |  |  | over 45 s | over 20 s |  | over 20 s |  | 69× (25,500) |  |  | over 45 s | failed | failed | - | over 45 s | failed | failed | over 45 s | - | - |  |
| C23/H200/build | 737 |  |  |  |  | over 45 s |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C23/H200/change | 737 |  |  |  |  | over 45 s |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C24/place | 171 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C24/mass | 0.20 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| C25/field-box | 114 | **0.8×** (91.5) | - |  |  | - | - | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C25/field-field | 221 | **0.5×** (108) | - |  |  | - | - | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C25/field+field | 245 | **0.6×** (144) | - |  |  | - | - | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C26/grid3 | 13.8 | 7.8× (108) | 1.8× (24.4) |  |  | 117× (1,608) |  |  | - |  | - |  |  | - | - | - | - | 7.4× (102) | 3.1× (42.1) | **0.2×** (2.58) | - | - | - | - |
| C26/grid7x4x4 | failed | 291 | 75.5 |  |  | 6,225 | over 20 s |  | - |  | - |  |  | - | - | - | - | over 10 s | - | - | - | - | - | - |
| C26/grid6 | 11.1 | 40× (440) | 11× (122) |  |  |  | over 20 s |  | - |  | - |  | over 30 s | - | - | - | - |  | - | - | - | - | - | - |
| C26/grid10 | failed |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C26/wall6 | 52.8 | 5.0× (266) | **1.4×** (73.1) |  |  | 36× (1,916) |  |  | - |  | - |  |  | - | - | - | - | 6.6× (346) | - | - | - | - | - | - |
| C26/wall20 | 160 |  |  |  |  |  |  |  |  |  |  |  | over 30 s |  |  |  |  |  |  |  |  |  |  |  |
| C27/read/bracket-5 | 20.4 | **1.1×** (23.1) | - |  |  |  |  |  | - | - | failed |  |  | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/bracket-5 | 25.1 | **1.1×** (27.7) | - |  |  |  |  |  | - | - | failed |  |  | over 45 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/bracket-6 | 23.2 | **1.0×** (23.1) | - |  |  | over 45 s |  |  | - | - | failed |  |  | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/bracket-6 | 26.4 | **1.0×** (27.7) | - |  |  | over 45 s |  |  | - | - | failed |  |  | over 45 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/wavy-5 | 105 | **0.7×** (78.5) | - |  |  | 3.5× (367) |  |  | - | - | failed |  |  | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/wavy-5 | 134 | **0.7×** (91.6) | - |  |  | 7.6× (1,017) |  |  | - | - | failed |  |  | over 45 s | - | - | - | - | - | - | - | - | - | - |
| C27/read/wavy-6 | 105 | **0.7×** (78.5) | - |  |  | 3.4× (353) |  |  | - | - | failed |  |  | over 20 s | - | - | - | - | - | - | - | - | - | - |
| C27/cut/wavy-6 | 134 | **0.7×** (91.6) | - |  |  |  |  |  | - | - | failed |  |  | over 45 s | - | - | - | - | - | - | - | - | - | - |
| C28/crossing | 1.86 | 3.9× (7.30) | - | - |  | - | - | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |
| C28/roof | 1.81 | 6.0× (10.9) | - | - |  | - | - | - | - | - | - |  |  | - | - | - | - | - | - | - | - | - | - | - |

