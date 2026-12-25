# Heartwood and the other kernels

These programs measure how fast solid modelling kernels are, how much memory they take and how right they are, on the cases in [cases.md](cases.md). Every kernel reads the same list of cases, is measured with the same clocks, and has its answers checked against numbers that no kernel worked out. What came out is in [docs/research/07-baselines.md](../../docs/research/07-baselines.md).

## Repeat it

You need Rust, git and Python 3.12. For the kernels in C and C++ you also need CMake and a C++ compiler. On Linux they need a few libraries of the system too:

```sh
sudo apt install clang libgmp-dev libmpfr-dev libpng-dev libfreetype-dev libfontconfig-dev libcairo2-dev libpixman-1-dev libjson-c-dev
```

Close all other programs, and run this in the folder of this file:

```sh
pip install cadquery-ocp==8.0.1.1.0 manifold3d==4.0.0 numpy psutil
python rivals.py ../../../rivals
python run_all.py --rivals ../../../rivals
python table.py --out results/table.md
```

The second line downloads and builds the rivals into a folder outside this repository. That takes one to three hours, and 15 GB of disk. The third line runs every kernel on every case, one after another, which takes many hours, because some rivals need minutes for a case that Heartwood does in milliseconds. The last line writes the tables.

For a first look, `python run_all.py --quick --small --threads 1 --limit 20` leaves out the large cases. It takes a quarter of an hour for Heartwood, OpenCASCADE and Manifold, and about two hours with `--rivals` for all kernels. A kernel that is not there, because the second line did not run or could not build it, is left out with a note.

A part of it runs with, for example, `python run_all.py --kernels heartwood,occt --cases C4,C9 --parts time`. It replaces only the rows that it measured.

## The final run

`run_all.py` measures every case once. That is enough to find faults, and not enough to say that Heartwood is 1.5 times ahead, because two runs of the same program differ by some per cent. `final.py` repeats the comparisons until each of them is certain:

```sh
python final.py run --rivals ../../../rivals
python final.py report --table
python table.py --out results/table.md
```

The first line takes a night or two and needs nobody. It can be stopped at any time, also by a power cut, and the same line goes on from there. `--hours 10` stops in time, and every stop leaves a report in `results/final/`. A new version of Heartwood keeps the first look at the other kernels, which is the longest part. `python test_final.py` plays the whole run with invented kernels whose true ratios are known.

What it does:

- **A quiet computer.** The clock is used only when other programs have kept less than half a core busy for 30 seconds. The program watches them during each measurement too, and drops a round that was disturbed. Memory does not depend on this, so it is measured while the program waits. It also waits while a laptop runs on its battery, and keeps the computer awake.
- **First a look at everything.** Every way of running every kernel runs each case once. From then on only the ways count that come within 1.3 times of the best one of their kernel. This look only chooses. It is not part of the ratio.
- **Then rounds.** In a round, Heartwood and its rivals run the case one after another in random order, each in a new process. The ratio is taken within the round, so a slow hour changes both sides. The rounds of a case are spread over the whole run.
- **An interval that assumes nothing.** The ratios are sorted, and as many are left out at both ends as chance allows. The median of the true distribution then lies between the rest, whatever this distribution looks like. The program looks after 8, 12, 18, 27 and 40 rounds. At each look the chance is at most 0.5% that the true ratio is below the interval, and 0.5% that it is above. So a verdict on one rival is wrong with a chance of at most 2.5%, although there are five looks.
- **Three verdicts.** The goal is *reached* when the whole interval is at 1.5 or above for every rival. It is *missed* when the whole interval is below 1.5 for one of them. Otherwise it is *open*, and the case gets more rounds until its interval is 3% wide or 40 rounds are done. A decided case gets rounds until the interval of its best rival is 10% wide.
- **Less work where it is clear.** A kernel that needs ten times as long in the first look is not asked again, unless it is the best rival. Three rounds are enough where all of them say more than 4.5 times or less than half. The report then shows the range of these rounds. Memory hardly varies, so three rounds within 2% are enough, and 2% are added on both sides.
- **A limit on time.** A rival gets 30 times as long as Heartwood, and at least 30 seconds. If it has made its solids by then and works on the case for more than ten times Heartwood's time, that is its result. Otherwise it gets 10 minutes.

## Unfinished

The work stopped on 24 December 2026. Before the full run, someone has to look at these points.

- **Merge.** Heartwood's drawings need `heartwood::view::draw`, which comes with the branch `kernel`. After that merge, `crates/heartwood-bench/src/kernel.rs` needs its `drawing`. The same file needs `shell`, `fillet`, `chamfer`, `offset`, `offset_faces`, `draft`, `Shape::Loft`, `Shape::Screw` and `sketch` as soon as the kernel has them. Until then these cases are marked as missing for Heartwood.
- **Drawings that disagree.** next-brep is a factor of 2 off on `C29/plate32` and `C29/plate32/above`, and springrep on the second one, while OpenCASCADE agrees with both exact answers. Nobody has checked yet whether these kernels are wrong or whether they may count lines that lie behind each other in another way. If they may, `hidden` needs another right length.
- **Too much memory.** arris and cad-kernel took down a machine with 16 GB, most likely on `C4/N128/multi`, their first case. `final.py` stops a program that takes the memory of the computer, but that was never tried with these two.
- **remus.** Its runner has new functions and did not compile, because `remus-math` came from two places. The entry in `kernels.json` is repaired, and nobody has built it since.
- **SolveSpace** needs 11 to 16 ms for the sketch `C37/plate` and 0.4 ms for `C37/truss20`, which has nearly as many unknowns. Our bridge may be at fault.
- **Solvers without a runner:** ezpz, and the ones in remus, brepkit and vcad. The step `sketch` of `kernel-bench` is ready for them.
- **Not compared with any kernel yet:** `C32/drills` and `C32/boxes` on Heartwood and OpenCASCADE, `C31` on Heartwood, and everything in the new cases on solidcraft.
- **Words.** `cases.md` and `rivals.md` do not describe the cases C29 to C37, the new steps and planegcs yet.
- **The page `docs/benchmark.md`** with its pictures is not begun.

## What makes it fair

- **One list of cases.** `make_cases.py` writes `cases.json`, and all runners read it. A size or a name cannot differ between kernels.
- **One way to measure.** Kernels in Rust run through the crate [kernel-bench](../../crates/kernel-bench), kernels with a Python interface through `pybench.py`. Both do the same steps and use the same calls of the system.
- **Adapters from others.** Six Rust kernels run through the adapters of the [brep-conformance](https://github.com/springcraft-ai/brep-conformance) suite, which its authors wrote and reviewed. We did not change them. Only the crate that connects them to the suite is replaced, by the one in `protocol/`.
- **The same compiler settings.** All Rust kernels are built with the settings of Heartwood. SolidCraft keeps the ones its authors chose, as its largest crate needs more memory otherwise.
- **New solids for each run.** A kernel may remember things about a solid that it has seen. So each run starts from solids that were just made, and making them does not count.
- **Processor time for one thread.** On one thread the table compares processor time, which other programs disturb far less than the time on the wall. Each program is kept on as many cores as it has threads.
- **The best way of each kernel.** `kernels.json` lists several ways of running a kernel, and the table takes the fastest for each case. For OpenCASCADE these are the options that its manual gives for speed: no history, no check for solids that are inside out, tight boxes, gluing where solids only touch, and all of that in parallel. Manifold runs with each step finished and also in its lazy way, where a chain of steps is put together first and worked out once.
- **Memory as the system sees it.** The table compares how much the process grows at its peak, how much each result adds to the heap, and how much it takes once the solids that it came from are gone. No kernel has to help with that, so it is the same for all.
- **A crash counts for one case.** After a crash the next case starts in a new program. On Windows every rival's program gets the stack of 8 MB that Linux gives it, as some of them call themselves deeply.
- **Only right answers count.** A volume that is off by more than 1e-5 is a wrong answer, and so is a wrong count of points or hits. The table still shows it as `wrong`. Kernels without an exact volume are measured through a fine mesh and get more room.
- **Nothing can be the right answer.** The common part of two solids apart is empty. Some kernels then report an error when they are asked for the volume, or say that this is no solid. The runners count it as a volume of zero.

## What to keep in mind

- **Mesh kernels do another job.** Manifold, CGAL, geogram, libigl and the booleans of Cherchi et al. work on triangles. Here a circle has 128 sides, so a drilled plate has about 1.6e-4 more volume than the exact one. The table shows this error beside the time. Exact surfaces have no such error, and a mesh would need about 50,000 sides to a circle to come within 1e-9. On parts with flat faces only, such as C2, C9 and C26, both do the same job.
- **The language between.** OpenCASCADE and Manifold are called from Python, and so are the kernels in C and C++ that `rivals.py` builds. This adds a few microseconds to each call. On the smallest cases, which take 20 to 100 microseconds, that can be a tenth of the time. The 1000 moves of C24 need 1000 calls, so the frames are prepared before the clock starts.
- **One chord, no angle.** The suite's adapters take a chord for a mesh and no angle, so those kernels may make fewer or more triangles in C15. The rows have the number of triangles.
- **Small amounts of memory.** A process grows in steps, and a result that is only a number keeps nothing. Two peaks below 0.25 MB, or two results below 1 kB, are printed and not compared.
- **Meshes without a structure.** libigl and the booleans of Cherchi et al. take and return plain lists of points and triangles. So their results are as small as a mesh can be, and a program that wants to know which triangle lies next to which has to work that out first.
- **Stores that only grow.** brepkit and remus keep all solids in one store and never give memory back, also not for a solid that was deleted. So a result on its own still holds its operands there, and the number for it is large. A program could start a new store for each part, which our cases do between the runs.
- **Points name edges.** The suite's adapters find the edge for a fillet by a point, and that is part of their time. With 12 edges it is a small part.

## Files

| File | What it does |
|---|---|
| `cases.md` | Describes every case, with exact dimensions and exact answers |
| `make_cases.py`, `cases.json` | Write and hold the list of cases. The kept file counts, as other systems round the last digit of some numbers differently |
| `make_steps.py`, `steps/` | Write and hold the STEP files with rounded numbers |
| `gen_pairs.py`, `pairs.json` | Write and hold the 500 random pairs of C18 with a reference overlap for each |
| `kernels.json` | Every kernel: licence, how to get it, how to start it, and the ways of running it |
| `rivals.py` | Fetches and builds the rivals, each at a fixed commit |
| `run_all.py` | Runs the kernels and keeps `results/KERNEL.json` |
| `table.py` | Compares the results with Heartwood |
| `final.py`, `test_final.py` | The final run, which repeats until each verdict is certain, and its test |
| `fuzz.py` | Judges the random pairs |
| `common.py` | The random numbers, the pairs and the reference integrals |
| `pybench.py` | Measures a kernel that has a Python interface |
| `exact.py` | Exact answers for the drawings and the random cuts |
| `planegcs_bench.py`, `bridges/sketch.cpp` | FreeCAD's and SolveSpace's solvers for sketches, which join the case C37 |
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

## Decisions

Each entry has the choice, what else was weighed, and the reason.

1. **The cases are data.** Before, each runner had its own copy of the cases, and names and solids had drifted apart. A second way was one generator for each language. A file that all of them read cannot drift.
2. **Rust rivals run through the adapters of the brep-conformance suite.** The other way was a runner of ours for each of them. Their authors, or the authors of the suite, know better how to call them, and nobody can say that we called them badly. The adapters are built unchanged, with one crate replaced through Cargo's `patch`.
3. **Processor time on one thread, and time on the wall with all of them.** Time on the wall alone favours short runs on a busy machine: they fit between two interruptions, and long ones do not. Processor time alone would hide what threads gain.
4. **The least time is compared, and the median is kept beside it.** Everything that disturbs a run makes it longer, so the least is closest to the truth. It is the same rule for every kernel.
5. **Peak memory comes from the system, and kept memory from the heap.** Counting allocations inside each kernel would be more exact for the peak, but it only works for Rust. Before the peak is taken, the gaps in the heap are filled, as otherwise a kernel in a large process seems to need nothing.
6. **OpenCASCADE through its Python wheel.** A program in C++ would avoid a few microseconds for each call. The wheel is the build that most people use, installs with one line, and has the same library inside.
7. **Mesh kernels are compared, with their error beside the time.** Leaving them out would be easier to defend, as they do another job. But people choose between them, and on flat parts the job is the same.
8. **A wrong answer does not count as fast.** The limit is 1e-5 of the volume, far wider than our own goal of 1e-9, so that no rival is thrown out for rounding.
9. **Operands that a kernel uses up are copied off the clock.** SMLib and CGAL's corefinement change their operands. For SMLib the copy does not count. CGAL's copy does count, as it is made inside the bridge, and it is small beside the cut.
10. **A changed feature runs again from the point of the change.** No kernel here keeps a history, so C23 does what a CAD program on top of any of them has to do.
11. **128 sides to a circle for all meshes.** It is what the first version of this benchmark used for Manifold. `BENCH_SEGMENTS` changes it.
12. **No kernel may look up what it found in the run before.** Every run starts from new solids, which is enough for all kernels but brepkit. That one keeps the curves in which free-form surfaces met for the whole program, and it has no call to empty this store. Its runner pushes them out between the runs, off the clock. The other way was to count only the first run of a program, which would bring in the time to load it.
13. **Copies that share a solid are measured once, for every kernel that can tell.** Heartwood does so inside its own function for a list of copies. OpenCASCADE has no such function, but its copies say whether they share a shape, so its runner asks and measures the shape once. To measure each of the 1,000 copies would have made OpenCASCADE look several hundred times slower than a careful program on top of it is.
14. **Two numbers for the memory of a result.** Some kernels, such as arris, let a result share faces with the solids that it came from. A result then adds little while those solids are there, and that is a real gain for a program that keeps its history. But it holds on to them, so a part that stands alone costs more than that number says. Either number alone would favour one design, so both are measured and both have to reach the goal.
15. **The compiler that suits a kernel.** All C and C++ kernels are built with the compiler of the system, and the booleans of Cherchi et al. on Linux with clang. GCC moves arithmetic across their changes of the rounding mode, with their own options too, and most cases crash. A table with these crashes would show a fault of the compiler and not of the kernel.
16. **A result that the kernel turns down itself is `rejected`, and not `wrong`.** This holds for the random pairs. Some kernels return a solid with a list of places that they could not work out, or fall back to a mesh and say so. A program can see this and act on it. Nobody notices a wrong solid that passes the kernel's own check, so it is counted apart. The first version put both under `wrong`, which made careful kernels look careless.
17. **The final run compares within rounds and sorts the ratios.** A t-test on the times would need fewer rounds, but it assumes that errors are spread like a bell. Times are not: they have a long tail on one side. The bootstrap assumes less and is wrong too often with 8 values. Sorting needs no assumption but that the rounds are alike.
18. **The least of the runs in a process, and the median of the rounds.** Within a process, everything that disturbs makes a run longer, so the least is best. Between processes the layout of the memory changes, and that can go either way, so there the median is right.
19. **The program judges the computer by what others do.** The other way was to look at how much the times spread. But a load that stays the same for hours does not show in the spread, and it slows down programs with many threads more than others.
