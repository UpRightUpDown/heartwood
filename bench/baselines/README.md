# Competitor baselines

These scripts measure how fast and how correct other solid modelling kernels are on the cases in [cases.md](cases.md). Heartwood is compared against the numbers in `results/`. The findings are in [docs/research/07-baselines.md](../../docs/research/07-baselines.md).

## Files

| File | What it does |
|---|---|
| `cases.md` | Describes every case, with exact dimensions and exact answers |
| `common.py` | Timer, result files, splitmix64, the C18 pair generator, reference integrals |
| `cases_shared.py` | Tool lists used by more than one runner |
| `occt.py` | Runs the cases on OCCT |
| `manifold_bench.py` | Runs the cases on Manifold, with 128 segments to a circle |
| `solidcore/` | Rust program that runs the cases on SolidCore |
| `run_solidcore.py` | Calls that program one case at a time, with a limit of 120 s each |
| `cpu.py` | Prints the processor time of OCCT for the cases C19, C21 and C22 |
| `memory.py` | Compares the memory of a finished body in OCCT and in Heartwood |
| `table.py` | Prints the tables for the report from `results/` |
| `gen_pairs.py` | Writes `pairs.json`: the 500 C18 pairs and a reference overlap for each |
| `fuzz.py` | Runs C18 on one kernel and judges the results |

## Set up Python

You need `uv`, or Python 3.12 or another version that `cadquery-ocp` has a wheel for.

```sh
uv venv --python 3.12 .venv
uv pip install --python .venv cadquery-ocp==8.0.1.1.0 manifold3d==4.0.0 numpy psutil
```

Keep the environment outside the project folder, or make sure git ignores it.

## Run OCCT and Manifold

Close other programs first. The scripts write how many cores other programs used into each row as `other_cores`.

```sh
python occt.py                 # every case; allow half an hour
python occt.py C1 C2 C11       # only these sections
HEARTWOOD_MODES=serial python occt.py C4c
python manifold_bench.py       # every case except C4/N32/seq
python manifold_bench.py C9    # only the cases whose name starts with C9
python fuzz.py occt
python fuzz.py manifold
```

The section names for `occt.py` are the keys of `ALL` at the end of the file. Running a case again replaces its row.

Wall-clock times say little while other programs are busy. For distances, sections and splits, `cpu.py` prints the processor time of one thread instead. Heartwood's own benchmark prints its processor time in the column `cpu ms`.

```sh
python cpu.py distances
python cpu.py sections
RAYON_NUM_THREADS=1 cargo run --release -p heartwood-bench C19 C20 C21 C22
```

## Compare memory

```sh
cargo build --release -p heartwood --example memory
python memory.py ../../target/release/examples/memory.exe
```

Each kernel cuts the 32 x 32 holes of C4 out of a block, twice and then ten more times, and keeps every result. The script prints how much the private memory of the process grew for each of the ten. It takes half a minute. Two runs on 24 December 2026 gave 2.93 and 3.00 MB for Heartwood, and 7.67 and 8.88 MB for OCCT. That is what the process holds, with the gaps in the heap. `cargo run --release -p heartwood --example memory` counts the bytes that Heartwood asks for itself, which is 2.0 MB for this plate.

## Run SolidCore

This has not been done yet. The Rust program passes the type checker, but SolidCore itself did not finish building in the time available, so there is no `results/solidcore.json`. Allow well over half an hour for the build.

1. Clone https://github.com/tangency-labs/solidcore into an empty folder. On Windows, run `git config core.longpaths true` in the clone and then `git restore --source=HEAD :/`, because some of its test files have long paths. The results here use commit `4b2a82a6b67596b67422410307ed1475ebea6d9a`.
2. Copy `solidcore/` from this folder next to the clone, under the name `scbench`.
3. In `scbench`, run `cargo build --release`. One of the crates, `solidcore-kernel`, has 1.29 million lines. Its compiler process used over 7 GB of memory.
4. Run `python run_solidcore.py PATH/TO/scbench`.
5. Set `HEARTWOOD_PAIRS` to the full path of `pairs.json`, then run `python fuzz.py solidcore -- PATH/TO/scbench`.

## Add a kernel to C18

Write a program that takes `fuzz START` and prints one JSON object per line for each pair from `START` on. The keys are `id`, `va`, `vb`, and for each of `fuse`, `common` and `cut`: the volume under that name, `NAME_ms` and `NAME_valid`. Put a failure in `error`. Then run `python fuzz.py NAME -- COMMAND`.

## Results

`results/KERNEL.json` is one flat list. Each row has `case`, `kernel`, `mode`, `ms_median`, `ms_min`, `n`, `volume`, `area`, `faces`, `edges`, `vertices`, `valid` and `error`. A value that was not measured is `null`. Some rows also have `exact_volume`, `rel_volume_error`, `solids` or `other_cores`.

`results/fuzz-KERNEL.json` has every C18 pair and `results/fuzz-KERNEL-failures.json` has only the failures, with their seeds.
