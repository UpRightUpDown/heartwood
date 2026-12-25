# Mechanical parts

88 ordinary parts, each built from the same numbers with Heartwood, OpenCASCADE and Manifold. They are full of flush faces, tangent walls and holes that meet.

```sh
pip install cadquery-ocp==8.0.1.1.0 manifold3d==4.0.0 numpy psutil
export PYTHONPATH=../../python HEARTWOOD_LIBRARY=../../target/release/heartwood_capi.dll
python run.py
```

This checks every part with four sets of numbers, then measures time, then memory, writes `results.json` and prints a table. On another machine the command is the same. `python run.py --stages time --budget 1` repeats only the timing. Close other programs first. The last lines of the table say how much of its core a kernel really had; it should be close to 1.

- **Files.** There is one file for each family of parts. `shapes.py` has the drawings and the sums for exact volumes, `kernels.py` has the calls for each kernel, `worker.py` runs one kernel in its own process, and `clock.py` has the clock.
- **Seeds.** Seed 0 stands at the origin. The other seeds have other numbers, and are turned by quarter turns, turned by any angle, or turned and up to 5 m away.
- **What counts as right.** Volume and area must match a closed form to 1e-7. The number of lumps must be right, and the kernel's own check must accept the body. Points beside the surface must be on the right side; the truth about them comes from formulas that use no kernel. A mesh of a round part cannot match exactly, so for Manifold the error must be below 2e-4 with 256 sides to a circle, or fall by half when the sides double. Loose pieces with area and no volume count as a fault.
- **Time.** The clock covers everything that makes the part, from drawings and primitives to the last boolean. It counts processor time, and all kernels run one after another on the same core, which also keeps Manifold to one thread. Wall time would be unfair on a busy machine: a run of 1 ms fits between two interruptions, and a run of 100 ms does not. `wall_ms` in `results.json` has it all the same. The table shows the fastest batch of runs. `+merge` adds the step that joins faces which continue each other: Heartwood always does that, and OpenCASCADE only when asked.
- **Memory.** `kept` is what the process grows by for each finished part that it holds. `peak` in `results.json` is the most that it grows by while it builds one.

To add a part, write a function with `@part()` in one of the family files. It gets a kernel and a picker of numbers, and returns the body and a function for the exact volume and area.
