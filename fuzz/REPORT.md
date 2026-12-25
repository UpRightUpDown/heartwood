# What fuzzing and memory checkers found

This is the report on the first long run, on one machine with 4 cores. It started from
the branch `kernel` at `661a2d0`. [README.md](README.md) says how to run everything again.

## In short

- No memory error, no data race and no undefined behaviour in Heartwood's own code.
- The C interface never crashed, never leaked an object and never reported a mistake
  inside the library, in 597,873 rows of up to 24 calls. The promise in its header about
  threads holds.
- Nine faults are repaired, all in the readers of the two file formats and in the C
  interface: four kinds of files that ended in a panic, four that took minutes or far too
  much memory, and one leak.
- Eighteen faults of the kernel wait for a repair. Five of them give a **wrong solid
  without an error**, two of these on the plainest numbers, and `check` accepts three of
  the five. Eight more give wrong answers about a solid that is right. Each fault has a
  test in `crates/heartwood/tests/found_by_fuzzing.rs`.

## What ran

| Tool | On what | How long | Result |
|---|---|---|---|
| Miri, stacked borrows | C interface: unit tests, and 1,160 random calls of `hostile.rs`, without the thread pool | 23 min | clean |
| Miri, tree borrows | The same with the thread pool, 2,200 calls, and the new test for threads | 98 min | clean |
| Miri, stacked borrows, with AVX | `simd.rs`, eight test functions of `geom/nurbs` that go through `basis.rs`, and `topo/store.rs` | 10 min | clean |
| AddressSanitizer | All test programs of `heartwood`, `heartwood-step` and `heartwood-capi`, and the two new tests for threads | 23 min | one leak, repaired |
| ThreadSanitizer | The same | 19 min | clean |
| Fuzzing | The four targets, in four rounds | 3 hours, with 5 processes | see below |

Both sanitizers ran with a standard library that was built with them (`-Zbuild-std`).

| Target | Runs | Lines of the kernel, the readers and the C interface that it reached |
|---|---|---|
| `script` | 315,280 | 81% |
| `native` | 410,416 | 43% |
| `step` | 669,189 | 44% |
| `capi` | 597,873 | 51% |
| all together | 1,992,758 | 94% of the lines and 95% of the functions |

The runs include those in which a target read its inputs again after a restart. The
coverage counts everything in the crates `heartwood`, `heartwood-step`, `heartwood-io` and
`heartwood-capi`, whether a target can reach it or not. It is a little too low, because a
batch of inputs did not count when it took more than 100 seconds: 272 of 853 batches of
`script` and 57 of 305 of `native`.

After the second round 89% of the lines were reached. The gaps showed what was missing:
STEP files with swept surfaces, which our writer never makes, curves and surfaces that are
fitted to points, turns about an edge of the profile itself, copies that share a body, and
many questions about one body. The targets got these, and found the panic in the STEP
reader and several more faults of the kernel in the next hour.

At the end all targets still found new branches now and then, in rare mixtures of known
things. The last round found no new cause in files or in the C interface, and two in the
kernel. So `script` is the one to run longer.

## Repaired

Every repair started with a test that failed. The tests are in
`crates/heartwood/tests/save_hostile.rs`, `crates/heartwood-step/tests/hostile.rs` and
`crates/heartwood-capi/src/fail.rs`.

| Cause | Smallest input | Before | Now |
|---|---|---|---|
| `remove_seams` in the STEP reader took away one pair of uses of an edge and left others behind, so a face kept empty loops. | A ring whose face names its only boundary twice, `ADVANCED_FACE('',(#24,#24),#9,.T.)`. | Panic in `topo/chart.rs` | A warning names the face, and the solid is left out. |
| `track` in the STEP reader halved its steps where the place on a surface jumped, with no end to it. | A free-form rod of radius 1.000001e-7 and length 7.5, 7 kB. | 15 to 45 s | Less than a second. 1,434 other files give the same bits as before. |
| A saved file could name chunks that hold nothing, and the reader took memory for all numbers up to the highest. | 60 kB, a body with empty tables. | 1,019 bytes of memory for each byte of the file | At most 400. The rest is the list of chunks, which the format wants. |
| The guide of a saved section curve could jump or turn back. `check` looks at seven places of an edge and does not see it. | Two crossed rods, one number of a node changed. | A mesh of 89 points took 10 s to minutes | The file is refused. |
| A saved edge could go beyond the ends of its curve. | A line from 0 to 1 and an edge up to 1.125. | Assertion in debug builds, a wrong curve in others | The file is refused. |
| A saved free-form surface could have parameters up to 1e300. | A block with one knot changed. | Cuts and meshes took minutes | Parameters beyond 1e10 are refused. |
| A saved edge without vertices did not have to close. | A half circle as the rim of a cylinder. | Assertion as above | The file is refused. |
| The same for a free-form rim whose ends meet at an angle. | A rim with one knot changed. | Assertion as above | The file is refused. |
| The C interface kept the message of every panic that it caught. | Any call that gives `HW_ERROR_INTERNAL`. | A leak of the message each time | It is freed. |

With all the new rules, none of 200,934 bodies from random booleans was refused. Some of
them were free-form, scaled, very small or 100 metres away.

## Faults in the kernel

These are not repaired, because other people are at work there. The line numbers are those
of this branch. "Silent" means that nothing but the audit or a second measurement shows
the fault.

### Wrong solids

| Smallest input | What happens | Where |
|---|---|---|
| `union(torus(2, 1), cylinder(1, 1))`: the foot of a peg touches a ring all around its hole. A cone does the same. | Silent for `check`. The volume is 3.14 and not 42.62. The face of the ring has a slit of two loops on one circle, and what lies between them counts as empty. | `Chart::side_by_gap`, `topo/chart.rs:962` |
| `intersect(torus(2, 1), slab from y = 0.5 to 1.5)` | Silent for `check`. The volume is 80.2, and the whole ring has 39.5. One face with three loops becomes three faces. With 1.4999 it is right. | `Chart::torus_links`, `topo/chart.rs:1154` |
| Two blocks that overlap by 1e-6, one of them turned by about 3 degrees | The union has an edge that is 1.8 off its face. Two planes at an angle become one, because their common edge is only 1e-6 long. `check` refuses it, and the operation does not. | `merge_faces`, `boolean/sew.rs:146` |
| A circle that touches the axis, turned by less than a full turn | The face of the tube has loops that bound no region. `check` refuses it, and `revolve` does not. | `revolve`, `sweep/revolve.rs:21` |
| A rod of radius 1.000001e-7, cut along its axis | Silent for `check`. A lump of two faces without any volume. | `sew`, `boolean/sew.rs` |

### Right solids with wrong answers

| Smallest input | What happens | Where |
|---|---|---|
| `union(block(5, 2, 3), torus(3, 2) at (1, 0.5, 1.5))` | Silent. The box of the result begins at x = -0.005 and not at -4. `contains` says that (1, 1.5, 2) is outside, and rays miss the ring. | `LoopChart::column_in`, `topo/chart.rs:248` |
| A free-form ball, cut through both of its poles | Silent. Both halves have the volume 0. A part whose rim goes through one pole: 1.61 and not 3.71. | `free_face`, `mass.rs:1620` |
| A cone with the radii 6 and 6 + 1.5e-7, cut by a block | Silent. 154.72 and not 153.20, with an estimated error of 6e-13. `contains` is wrong for 55 of 3,000 points of a cone like it. | `ruled_face`, `mass.rs:1348`, and `contains` in `query.rs` |
| A cone that leans by 1e-7 under a block | Silent. 34,573.9 and not 34,329.6. | `ruled_face`, `mass.rs:1348` |
| Two small blocks 9 km from each other | Silent. The volume is off by 6e-4, and `Mass::error` says 5e-8. The error grows with the square of the distance. | `plane_face`, `mass.rs:761` |
| A ray through the tip of a cone | It comes out twice. | `ray`, `query.rs:158` |
| A plate of 1e-5 beside a block, 1.05e-7 apart | `clash` says that they are apart, and `distance` that they touch. | `relate/decide.rs` |
| A drawing with the corner (1.8e308, 1.8e308) | It is accepted, and its area is not a number. The C interface refuses such numbers itself. | `Draw::build`, `sweep/draw.rs:60` |

### The judges

| Smallest input | What happens | Where |
|---|---|---|
| A cylinder whose rims are half circles without vertices | `check` accepts it. | `topo/check.rs:49` |
| A point on the axis of a ring or beyond the tip of a cone, when the axis is not along x, y or z, or on the axis of a free-form ball | The audit says 1, -0.03 and -1 for windings that are 0, 0 and 1. The kernel is right here. | `solid_angle`, `audit.rs:153` |

### Slow

| Smallest input | How the time grows | Where |
|---|---|---|
| A ring with a tube of 0.005, 100 metres out, united with a small cone | Stopped after five minutes, and less than a millisecond at the origin. Rounding makes 67,526 segments and 9,012 turning points out of the border, and the time is their product. | `Chart::torus_links`, `topo/chart.rs:1154` |
| The volume of a free-form block | Ten times as long for each ten times farther from the origin: 0.1 ms there, 13 ms at 100 m, 850 ms at 9 km. Audits and the STEP reader wait for the same function. A STEP file of 3.4 kB took 1.2 s. | `refine`, `mass.rs:562` |
| Two free-form blocks that touch along an edge, not at their corners | 750 ms, and 1.4 ms when their corners meet. With one exact block it is 0.8 ms. | `follow`, `intersect/pierce.rs:188` |

Three more are known only as inputs, without a test. The mesh of a free-form face takes
time with the distortion of its parameters: files with 35 expected points took minutes or
3 GB, and `heartwood_io::points` does not see it coming. The distance between a free-form
ball and a cone takes 3 ms up to 100 metres apart and 700 ms at 1 km. The volume of one
damaged STEP solid took 29 s.

### Ordinary inputs that are refused

- `intersect` of a unit block with a free-form frustum that touches it in the plane
  z = 1: "contradictory evidence about face 1".
- The STEP writer finds no seam for the outer face of two crossed rings, so other systems
  may reject the file. The reader takes it.
- `extrude` refuses an ellipse, and a circle at a slant: "its wall would be a cylinder that
  is not round".

## What was not reached

These functions were never reached, apart from comparisons, defaults and texts of errors.

| Function | An input that would reach it |
|---|---|
| Most of `topo/region.rs`: the grid for a face with more than ten straight sides, and the tree of its edges | More than 24 questions about a prism with eleven sides or more. The scripts draw up to eight corners. This is the largest gap. |
| `far_wall` in `boolean/plane.rs` | A cut or section in a plane that holds an edge of the body but none of the faces beside it. |
| `trace` in `intersect/free/mod.rs` | A program that calls it. The booleans use another function beside it. |
| `common_plane` in `sweep/extrude.rs` | An extrusion with draft where two arcs meet at a corner. |
| `extrude_symmetric` | A call of it. |
| `NurbsCurve::approximate`, `NurbsSurface::approximate`, `parabola_arc` and `make_compatible` | Calls of these functions with a formula or a frame. |
| `prism` in `primitives.rs` | A call of it. The C interface makes prisms from profiles. |
| `Report::check`, `is_new` and `follows` | An operation that gives a report. None does so far. |
| `mesh_all` in `heartwood-io` | The command line, which meshes several bodies at once. |
| `join` in `mesh/mod.rs` | A mesh that is made by several threads. The tests for threads do that. |
| `straight_edge` in `solid.rs` of the STEP reader | A `POLY_LOOP` whose corners fit a faceted solid. |
| `internal` in `fail.rs` of the C interface | A panic in the library. There was none. |

Miri did not run the following, because it is about a thousand times slower than the
processor: the booleans, meshes and sweeps of the kernel beyond what the C interface
called, the projection and fitting tests of `geom/nurbs`, `native.rs` of the C interface
(stopped after 40 minutes without a complaint), and in `header.rs` the comparison of all
arguments. The tests that start a C compiler or Python cannot run under it. One run of
1,100 calls was stopped after 50 minutes, also without a complaint.

## Decisions

- **Faults are collected, and the run goes on.** The first inputs already showed
  a fault, at which a usual target would have stopped every time. So the targets catch a panic, sort by cause and
  keep the smallest input. A fault still ends the program when nobody sets
  `HEARTWOOD_FINDINGS`.
- **No sanitizer for the kernel and the readers.** They are safe Rust except for a few
  lines that Miri covers, and they run faster without it. The C interface runs with
  AddressSanitizer.
- **No threads in the targets.** An input must always take the same way through the code.
  Threads have tests of their own.
- **Overflow checks and debug assertions are on.** Three findings are assertions that a
  release build does not have. It goes on with a wrong curve instead.
- **Only bodies that pass `check` go on from a file.** The documentation asks callers to
  check a file from a stranger.
- **Some checks were left out on purpose** after their cause was known, because they hid
  others: volumes of parts very far apart, audits of bodies smaller than 1e-5, and seven
  of eight audits of free-form bodies, which take seconds.
- **Miri needs `libm` without assembly.** I changed that in a copy, not here.
- **Miri reports `crossbeam-epoch`**, which `rayon` uses, under stacked borrows. That is
  a known disagreement about rules that are still open, and tree borrows accepts it. So
  stacked borrows ran without the thread pool.
- **The new rules for saved files are strict where the kernel itself is.** A ring has to
  lie on a curve that the kernel calls closed. A plain test of the distance between its
  ends let a panic through.
- **The STEP reader refuses a face that names a boundary twice.** Before, it sometimes
  took it for the whole surface without a word.
- **`save.rs` was formatted in a commit of its own**, so that the repairs stay readable.
- **The list `known.txt`** lets the weekly job fail only for something new.
- The job for GitHub Actions is text in the README, as asked.
