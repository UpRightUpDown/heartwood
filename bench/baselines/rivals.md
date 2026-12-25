# The other kernels

Every open source kernel for exact solids that we found on 24 December 2026, the mesh kernels that do the same work on triangles, and two libraries for splines. `kernels.json` has the exact commits, and `rivals.py` builds them.

## Measured

| Kernel | Language | Licence | Last change seen | What it can do | How it runs here |
|---|---|---|---|---|---|
| [OpenCASCADE](https://github.com/Open-Cascade-SAS/OCCT) 8.0.1 | C++ | LGPL-2.1 with exception | 24 Dec 2026 | Everything in our cases | The wheel `cadquery-ocp`, `occt.py` |
| [springrep](https://github.com/springcraft-ai/springrep) 2.6.1 | Rust | MIT or Apache-2.0 | 24 Dec 2026 | Everything but slabs with a free-form floor | The adapter of the suite |
| [next.BREP](https://github.com/mmiscool/next.BREP.io_RUST_BREP_KERNEL) 0.40.0 | Rust | Its own. Changes must be given to its company, so this is not open source in the strict sense | 24 Dec 2026 | The same | The adapter of the suite. 25 minutes to build, as it brings a renderer |
| [SolidCraft](https://github.com/tangency-labs/solidcraft) 0.69.1, kernel solidcore | Rust | Apache-2.0 | 24 Dec 2026 | Booleans, fillets, chamfers, shells, STEP | The adapter of the suite. One crate has 1.3 million lines |
| [SMLib](https://github.com/NVIDIA-Omniverse/usd-brep) from NVIDIA's usd-brep | C++ | Apache-2.0 | 19 Dec 2026 | Booleans, fillets, chamfers, shells, no STEP | [smlib-rs](https://github.com/abstractFlo/smlib-rs), which has fixes of its own, and `runners/smlib` |
| [arris](https://github.com/arris-labs/arris) 0.15.0 | Rust | MIT or Apache-2.0 | 21 Dec 2026 | Booleans, fillets, chamfers, shells, STEP, no slabs | The adapter of the suite |
| [cad-kernel](https://crates.io/crates/cad-kernel) 0.42.1 | Rust | MIT or Apache-2.0 | 24 Dec 2026 | Booleans, fillets, shells, STEP, no chamfers | The adapter of the suite |
| [anvil-brep](https://github.com/swperb/anvilcad) 0.2.0 | Rust | MIT or Apache-2.0 | 10 Dec 2026 | Booleans of two solids, blends, shells | The adapter of the suite |
| [remus](https://github.com/esaueng/remus) 2026.2.2 | Rust | Apache-2.0 | 24 Dec 2026 | Booleans, fillets, chamfers, shells, STEP | `runners/remus`. Its layout is that of brepkit |
| [brepkit](https://github.com/andymai/brepkit) 4.12.12 | Rust | AGPL-3.0 | 21 Dec 2026 | The same, and distances, sections and splits | `runners/brepkit`. When an exact boolean fails it makes one of triangles, which the runner reports |
| [vcad](https://github.com/muni-works/vcad) 0.10.0 | Rust | MIT for the crates, Apache-2.0 for the project | 24 Dec 2026 | Booleans, which may fall back to triangles, and blends of all edges at once | `runners/vcad` |
| [truck](https://github.com/ricosjp/truck) at 32d7780 | Rust | Apache-2.0 | 24 Dec 2026 | Booleans of two solids with a tolerance, STEP | `runners/truck` |
| [monstertruck](https://github.com/virtualritz/monstertruck) 0.4.3 | Rust | Apache-2.0 | 23 Nov 2026 | The same, grown out of truck | `runners/monstertruck` |
| [keel](https://github.com/redwoodrhetorica/keel) 0.1 | Rust | GPL-3.0 or later | 30 Jun 2026 | Booleans, some fillets, STEP. Its cones end in a point, so the runner turns a cut cone from its outline | `runners/keel` |
| [SolveSpace](https://github.com/solvespace/solvespace) at 1afc496 | C++ | GPL-3.0 or later | 23 Dec 2026 | Booleans of two extruded or turned solids | `bridges/solvespace.cpp` |
| [Manifold](https://github.com/elalish/manifold) 4.0.0 | C++ | Apache-2.0 | 24 Dec 2026 | Booleans of meshes | Its wheel, `manifold_bench.py` |
| [CGAL](https://github.com/CGAL/cgal) 6.2.1, Nef polyhedra | C++ | GPL-3.0 or later | 23 Dec 2026 | Exact booleans of polyhedra | `bridges/cgal.cpp` |
| CGAL 6.2.1, corefinement | C++ | GPL-3.0 or later | 23 Dec 2026 | Booleans of two meshes | `bridges/cgal.cpp` |
| [geogram](https://github.com/BrunoLevy/geogram) 1.10.2, by Lévy | C++ | BSD-3-Clause | 20 Dec 2026 | Booleans of up to 32 meshes | `bridges/geogram.cpp` |
| [Cherchi, Pellacini, Attene, Livesu](https://github.com/gcherchi/InteractiveAndRobustMeshBooleans) | C++ | MIT | 10 Jun 2024 | Booleans of up to 32 meshes | `bridges/cherchi.cpp`. It has the predicates of Attene inside |
| [libigl](https://github.com/libigl/libigl) 2.6.3 | C++ | MPL-2.0, and GPL-3.0 for the booleans | 23 Dec 2026 | Exact booleans of two meshes, on top of CGAL | Its wheel, `mesh_kernels.py` |
| [SISL](https://github.com/SINTEF-Geometry/SISL) 4.7 | C | AGPL-3.0 | 10 Dec 2026 | Curves in which two spline surfaces meet | `bridges/sisl.c`, C28 only |
| [GoTools](https://github.com/SINTEF-Geometry/GoTools) 5.0 | C++ | AGPL-3.0 | 23 Dec 2026 | The same | `bridges/gotools.cpp`, C28 only |

## Not measured, and why

| Project | Licence | Last change seen | Why not |
|---|---|---|---|
| [BRL-CAD](https://github.com/BRL-CAD/brlcad) | LGPL-2.1 and BSD | 24 Dec 2026 | Its build first builds `bext`, a collection of about 75 other libraries with LLVM, Qt, OpenCV, GDAL and OpenVDB among them. Its own `INSTALL` calls that "a VERY large and long compile". That is not possible here in reasonable time, on a machine with 16 GB of memory that others use too |
| [Fornjot](https://github.com/hannobraun/fornjot) | 0BSD | 19 Jun 2026, archived | Its author has ended it. The last release, 0.49.0 of March 2024, has no booleans of two solids |
| [Gensolid](https://github.com/LAU-MARS/Gensolid) | Apache-2.0 | 11 Nov 2026 | It calls itself pre-alpha. Its booleans cover flat faces and a few cuts of turned and swept solids, and its STEP writer flat faces only |
| [CadKit](https://github.com/civilkit/cadkit-kernel) | MIT or Apache-2.0 | 24 Dec 2026 | It takes a whole part as a list of features in JSON and has no call for a boolean of two given solids |
| [popkern](https://github.com/popkern-dev/popkern) | AGPL-3.0 | 24 Dec 2026 | Parts are scripts. The crates under them have no interface that is meant for others |
| [Aetheris](https://github.com/yuechen-li-dev/Aetheris) | AGPL-3.0 | 24 Dec 2026 | Written in C#, for which this PC has no compiler |
| [Kerf](https://github.com/amywork777/kerf) | None given | 12 Oct 2026 | Without a licence nobody may use it |
| ryucad, solidgrad, Nurbix, Roshera, rcad-kernel, kern, Stereon, barocss/cad | Various | December 2026 | Found by searching GitHub for "brep kernel". They have between 0 and 7 stars and no published release that we know of. We looked at their descriptions only |
| [cork](https://github.com/gilbo/cork) | LGPL | 28 Jul 2020 | A mesh kernel that nobody has worked on for six years. Its successors above cover the same method |
| cadrum, opencascade-rs, occt-wasm, opencascade-hs, OCCT-Rust | Various | December 2026 | They wrap or translate OpenCASCADE, which is measured |

A list like this is out of date after a week. To look again, search GitHub for "brep kernel" by the date of the last change, and look at the registry of the [brep-conformance](https://github.com/springcraft-ai/brep-conformance) suite.

## How they were built

Each download has a folder of its own outside this repository. We read the build scripts of every kernel before we ran them: the ones of springrep and next.BREP work out a hash of the sources, those of SolidCraft turn lists in text files into code, and the one of smlib-rs calls the C++ compiler. The build scripts of the usual libraries that they depend on were not read one by one. No code of any of them is in Heartwood, or in the runners beyond the calls of their interfaces.
