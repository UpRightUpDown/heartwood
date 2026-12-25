# Repair the booleans that real parts need

Start from `origin/kernel` and work on the branch `claude/real-booleans`. A run over 10,728 STEP files that people drew is described in `bench/real/README.md`, with 23 causes in the order of the files they hit. You repair the causes 1, 3, 12, 15 and 19, all of them in the booleans. Together they stop about 1,500 files.

You own `crates/heartwood/src/boolean/split.rs` and `boolean/label.rs`. The builder of the booleans works in `topo/chart.rs` (faces on rings, and the rules for sides) and in `boolean/sew.rs`, another one changes `boolean/arrange.rs` for speed, and a third one the files in `intersect`. Where a cause lies in their files, make the repair small and in a commit of its own, and say so in the message. For this job the rule in the common brief that you do not repair the kernel does not hold.

1. **The cut boundary of a face does not close (703 files).** Mostly rounded rims, cut through the axis and joined again, such as the head of a screw ISO 4762. The small input is `disc with a rim` in `cargo run --release -p heartwood-bench -- reduced`.
2. **Contradictory evidence about a face (589 files).** Cones that are nearly cylinders and meet their own copy, discs and tubes that are rounded over their whole height. Small inputs: `cone that is nearly a cylinder`, `disc rounded over its whole height`, `tube with a round edge`.
3. **The loops of a face do not bound one region (101 files)**, mostly pin sockets, where faces on one plane are joined and a loop of two edges without a width stays. Nobody has a small input yet. Make one.
4. **The result does not close along an edge (68 files)**, small input `pin in a blind slot`, and **the boundary of a result has a gap (50 files)**.

For each cause:

- Get two of the smallest files that the report names with `bench/real/sources.py` and run the failing step alone, as the report shows. Reduce it to a few numbers, and write a test that fails.
- Find the reason, not the place where it shows. Read notes 08, 09, 10 and 17 in `docs/research` for the theory (what bounds a solid, how tolerances add up, which contacts there are). Ask what has to be true for the step to be right, who guarantees it, and why it was not true here. Two measurements of one thing that disagree are the usual reason, and the repair is then to measure once.
- Repair it so that the whole kind of input works, turned, far away and in the other order.
- Then run 500 files of `abc` and 300 of `freecad` through the booleans with the program before and after, and compare. No step may get worse.

After each cause, run all tests, clippy, `heartwood-bench -- fuzz` (0 of 500 may fail) and `digest`, and push. When all are done, run the campaign again on 3,000 files, bring the table in `bench/real/README.md` up to date with the commit and the date, and give the new order of the causes in your report.
