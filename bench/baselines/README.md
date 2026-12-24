# Heartwood and the other kernels

These programs measure how fast solid modelling kernels are, how much memory they take and how right they are, on the cases in [cases.md](cases.md). Every kernel reads the same list of cases, is measured with the same clocks, and has its answers checked against numbers that no kernel worked out. What came out is in [docs/research/07-baselines.md](../../docs/research/07-baselines.md).

## Repeat it

You need Rust, git and Python 3.12. For the mesh kernels you also need CMake and a C++ compiler. Close all other programs, and run this in the folder of this file:

```sh
pip install cadquery-ocp==8.0.1.1.0 manifold3d==4.0.0 numpy psutil
python rivals.py ../../../rivals
python run_all.py --rivals ../../../rivals
python table.py --out results/table.md
```

The second line downloads and builds the rivals into a folder outside this repository. That takes one to three hours, and 20 GB of disk. The third line runs every kernel on every case, one after another, which takes many hours, because some rivals need minutes for a case that Heartwood does in milliseconds. The last line writes the tables.

For a first look, or to find faults, `python run_all.py --quick` takes about an hour. Without the second line only Heartwood, OpenCASCADE and Manifold run, and the others are left out with a note.

A part of it runs with, for example, `python run_all.py --kernels heartwood,occt --cases C4,C9 --parts time`. It replaces only the rows that it measured.

## What makes it fair

- **One list of cases.** `make_cases.py` writes `cases.json`, and all runners read it. A size or a name cannot differ between kernels.
- **One way to measure.** Kernels in Rust run through the crate [kernel-bench](../../crates/kernel-bench), kernels with a Python interface through `pybench.py`. Both do the same steps and use the same calls of the system.
- **Adapters from others.** Six Rust kernels run through the adapters of the [brep-conformance](https://github.com/springcraft-ai/brep-conformance) suite, which its authors wrote and reviewed. We did not change them. Only the crate that connects them to the suite is replaced, by the one in `protocol/`.
- **The same compiler settings.** All Rust kernels are built with the settings of Heartwood. SolidCraft keeps the ones its authors chose, as its largest crate needs more memory otherwise.
- **New solids for each run.** A kernel may remember things about a solid that it has seen. So each run starts from solids that were just made, and making them does not count.
- **Processor time for one thread.** On one thread the table compares processor time, which other programs disturb far less than the time on the wall. Each program is kept on as many cores as it has threads.
- **The best way of each kernel.** `kernels.json` lists several ways of running a kernel, and the table takes the fastest for each case. For OpenCASCADE these are the options that its manual gives for speed: no history, no check for solids that are inside out, tight boxes, gluing where solids only touch, and all of that in parallel. Manifold runs with each step finished and also in its lazy way, where a chain of steps is put together first and worked out once.
- **Memory as the system sees it.** The table compares how much the process grows at its peak, and how much of its heap each result keeps. No kernel has to help with that, so it is the same for all.
- **Only right answers count.** A volume that is off by more than 1e-5 is a wrong answer, and so is a wrong count of points or hits. The table still shows it as `wrong`. Kernels without an exact volume are measured through a fine mesh and get more room.

## What to keep in mind

- **Mesh kernels do another job.** Manifold, CGAL, geogram, libigl and the booleans of Cherchi et al. work on triangles. Here a circle has 128 sides, so a drilled plate has about 1.6e-4 more volume than the exact one. The table shows this error beside the time. Exact surfaces have no such error, and a mesh would need about 50,000 sides to a circle to come within 1e-9. On parts with flat faces only, such as C2, C9 and C26, both do the same job.
- **The language between.** OpenCASCADE and Manifold are called from Python, which adds a few microseconds to each call. That matters for nothing but the 1000 moves of C24, where the frames are prepared before the clock starts.
- **One chord, no angle.** The suite's adapters take a chord for a mesh and no angle, so those kernels may make fewer or more triangles in C15. The rows have the number of triangles.
- **Small amounts of memory.** A process grows in steps. Peaks below 0.25 MB are printed and not compared.
- **Points name edges.** The suite's adapters find the edge for a fillet by a point, and that is part of their time. With 12 edges it is a small part.

## Files

| File | What it does |
|---|---|
| `cases.md` | Describes every case, with exact dimensions and exact answers |
| `make_cases.py`, `cases.json` | Write and hold the list of cases |
| `make_steps.py`, `steps/` | Write and hold the STEP files with rounded numbers |
| `gen_pairs.py`, `pairs.json` | Write and hold the 500 random pairs of C18 with a reference overlap for each |
| `kernels.json` | Every kernel: licence, how to get it, how to start it, and the ways of running it |
| `rivals.py` | Fetches and builds the rivals, each at a fixed commit |
| `run_all.py` | Runs the kernels and keeps `results/KERNEL.json` |
| `table.py` | Compares the results with Heartwood |
| `fuzz.py` | Judges the random pairs |
| `common.py` | The random numbers, the pairs and the reference integrals |
| `pybench.py` | Measures a kernel that has a Python interface |
| `occt.py`, `manifold_bench.py`, `mesh_kernels.py` | OpenCASCADE, Manifold, and the other mesh kernels |
| `splines.py`, `solvespace.py` | SISL and GoTools, which have no solids and only join the spline case C28, and SolveSpace |
| `bridges/` | The bridges from Python to the kernels in C and C++ |
| `protocol/` | Lets the adapters of the brep-conformance suite run our cases |
| `runners/` | Programs for the Rust kernels that have no such adapter |

## Add a kernel

Write a class with some of the functions of `Kernel`, in `pybench.py` for Python or in the crate `kernel-bench` for Rust, and call `run` with it. A function that is left out counts as missing. Then add an entry to `kernels.json`. `mesh_kernels.py` and `runners/smlib` are short examples.

## Add a function to Heartwood

When Heartwood learns to round an edge, `fn fillet` in [crates/heartwood-bench/src/kernel.rs](../../crates/heartwood-bench/src/kernel.rs) is all that the cases C11, C15 and C16 wait for. The same goes for `chamfer` and `shell`.

## While working on Heartwood

`cargo run --release -p heartwood-bench C4 C9` prints a table for some cases, and `cargo run --release -p heartwood-bench fuzz` checks the random pairs with the audit of the kernel as well. Both end with a failing exit code when an answer is wrong.
