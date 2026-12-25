# Performance architecture

This note covers how Heartwood should store topology, share versions, search space, run in parallel and do arithmetic. Where a number decides the design, it was measured on the laptop described below.

[Note 15](15-theory-structures.md) has the theory: what a small change costs at least, what old versions cost, and when threads leave a result unchanged. [Note 14](14-theory-meshes.md) has that of meshes.

## How the numbers were taken

- Machine: Intel Core Ultra 7 155U (2 P-cores, 8 E-cores, 2 LP-E cores, 14 threads), 32 GB RAM, Windows 11, Balanced power plan. It has AVX2 and FMA.
- Compiler: rustc 1.100.1, `opt-level=3`, one codegen unit. "v3" means `-C target-cpu=x86-64-v3`. "Baseline" means plain x86-64 with SSE2.
- Crates: `wide` 1.8.0, `robust` 1.2.0, `geometry-predicates` 0.3.0, `imbl` 7.1.0, `libm` 0.2.16, `rayon` 1.12.0.
- Other programs used 50 to 60% of the CPU. Each sample lasts at least 50 µs on a P-core thread. A calibration loop runs before and after it, and the sample counts only if the core ran near full speed. Values are medians of the samples kept.
- Values marked * had fewer than five clean samples, so they are medians of all samples and read high.

The v3 build is used unless stated. Worker threads in the four-thread tests were not pinned. The benchmark source was scratch code and is not in this project.

## Topology storage

The test is a closed body of 100,000 four-sided faces with 400,000 fins. The walk visits every fin of every face, follows `next` and `mate`, and reads the neighbouring face.

| Layout | Faces in order, ns per fin | Faces shuffled, ns per fin |
|---|---|---|
| `u32` columns, flat | 0.56 | 1.11 |
| `u32` columns, `Arc` chunks of 64 | 1.87 | 2.98 |
| 24-byte fin records, flat | 2.58 | 10.96* |
| 24-byte fin records, `Arc` chunks of 64 | 3.65 | 16.55 |
| 24-byte fin records, two-level chunks | 4.24 | 22.51* |
| One heap object per fin, pointers | 18.92* | 28.15* |

Three things follow.

1. Columns beat records because a walk reads one or two fields per fin. A 4-byte column for 400,000 fins is 1.6 MB, and the records are 9.6 MB.
2. Copy-on-write columns are about ten times faster than one heap object per entity. The column test used a flat spine. The two-level form was measured only on records, where it added 16 to 36%.
3. Order matters as much as layout. Shuffled records are 4.5 times slower than ordered ones, so a body should be renumbered after import and after large booleans.

Bevy makes the same split. Its default [table storage](https://docs.rs/bevy/0.13.1/bevy/ecs/component/enum.StorageType.html) is column-oriented for fast iteration, and sparse sets hold components that are added and removed often. Each column also carries [change ticks](https://docs.rs/crate/bevy_ecs/latest/source/src/storage/table/mod.rs), which let a system ask what changed. Rerun stores [column chunks](https://docs.rs/crate/re_chunk_store/latest).

A fin needs `next`, `mate`, `loop`, `edge` and `vertex`. With `u32` ids that is 20 bytes per fin before geometry.

### Handles

Use two kinds of id. Inside the kernel, an id is a plain `u32` that is valid for one body version. At the API, a handle is 64 bits: a 32-bit slot and a 32-bit generation. The generation is checked once, on entry. The columns then stay at 4 bytes and inner loops do no checks.

## Persistent bodies

Parasolid records [partition marks, with deltas between them](https://www.q-solid.com/Parasolid_Docs/chapters/fd_chap.42.html). Moving to an adjacent mark applies a delta and creates the reverse one, so going back costs time proportional to the change, and only one state is live at a time. A persistent body keeps every version live and readable from any thread. Databases work this way: [LMDB](http://www.lmdb.tech/doc/) copies changed pages, so readers never block a writer.

The test holds 100,000 records of 32 bytes. "Edit" means clone the vector, change 10 random records and drop the old version. "Two-level" puts chunk pointers in shared pages of 32.

| Structure | Sequential read, ns | Random read, ns | Edit, µs |
|---|---|---|---|
| Flat `Vec` | 0.54 | 1.01 | 964 |
| Chunks of 16, flat spine | 0.86 | 1.46 | 60.3 |
| Chunks of 32, flat spine | 0.76 | 1.13 | 31.4 |
| Chunks of 64, flat spine | 0.73 | 1.07 | 17.4 |
| Chunks of 128, flat spine | 0.72 | 1.03 | 10.1 |
| Chunks of 16, two-level | 1.35 | 2.49 | 7.2 |
| Chunks of 32, two-level | 1.26 | 1.40 | 6.6 |
| Chunks of 64, two-level | 0.98 | 1.36 | 6.4 |
| Chunks of 128, two-level | 0.94 | 1.30 | 6.2 |
| `imbl::Vector` | 10.23 | 82.96 | 10.9 |

- With a flat spine, the edit cost is mostly the reference count updates on every chunk. That grows with the body, and over a long history with the square of the number of edits (proposition 6 of [note 15](15-theory-structures.md)). Two levels divide the number of these updates by about 32. A tree of bounded width removes the growth. The kernel's store had one level on 24 December 2026.
- Two-level chunks of 64 make an edit 150 times cheaper than copying the `Vec`, for 0.35 ns more per random read.
- Reading a chunk as a slice costs 0.61 ns per record, close to the flat `Vec`. Loops over whole columns should take slices.
- `imbl`, a [relaxed radix balanced vector](https://infoscience.epfl.ch/record/169879), pays for concatenation and insertion in the middle. Arenas need neither. Its 83 ns random read rules it out.
- Keeping 1,000 undo states cost 6.5 µs per step. By arithmetic, each step holds about 24 KB, so 1,000 steps hold about 24 MB. Full copies would hold 3.2 GB.

## Spatial search

The boxes are `f32`, one primitive per leaf. "Spheres" is two spherical bodies whose faces overlap along a ring, which is the usual shape of a boolean. "Dense" is boxes filling the same cube, which is a worst case. All pair tests returned identical pair sets.

| Step, ms | 10k spheres | 100k spheres | 10k dense | 100k dense |
|---|---|---|---|---|
| Build, binned SAH, 1 thread | 2.72 | 57.3 | 2.23 | 53.5* |
| Build, Morton order, 1 thread | 0.82 | 23.6* | 0.69 | 12.0 |
| Collapse to 4-wide | 0.23 | 7.6* | 0.23 | 6.1 |
| Pairs, binary, scalar | 0.200 | 1.40* | 9.23 | 160* |
| Pairs, 4-wide layout, scalar code | 0.203 | 2.13* | 13.27 | 185* |
| Pairs, 4-wide `f32`, SSE | 0.066 | 0.339 | 4.06 | 89* |
| Pairs, 4-wide `f64`, AVX | 0.088 | 0.381 | 7.21 | 98* |
| Pairs, 4-wide SSE on the Morton tree | 0.081 | 0.406 | 5.72 | 109* |
| Pairs found | 3,961 | 11,253 | 126,507 | 1,328,055 |
| Full refit, binary | 0.037 | 0.631 | 0.031 | 0.627 |

- The gain comes from SIMD, not from the wide tree. The same 4-wide tree with scalar code is no faster than the binary tree. With SSE it is 2.3 to 3 times faster on 10k boxes.
- `f32` boxes beat `f64` boxes by 12 to 78% where samples were clean, use half the memory, and need only SSE2. They must be rounded outward from `f64`. Embree also keeps single-precision bounds, and [Double-Down](https://double-down.readthedocs.io/en/latest/methodology/implementation.html) widens them to make double-precision queries safe.
- For the 100k spheres, one SAH build costs 169 times as much as the search. Heartwood must never rebuild a tree it could update.
- These are typical inputs. For a tree built by a greedy rule there are inputs on which a search visits every node and finds nothing, so no bound holds for all inputs ([note 15](15-theory-structures.md)).

A 4-wide tree stored in the two-level vector was cloned and refitted along the paths of 10 random leaves. With 16-node chunks this took 5.8 µs at 10k faces and 22 µs at 100k (90 node writes). A new body version therefore gets its own tree for about 1/2,600 of the cost of a build.

Refitting lets quality decay. Parry met this problem: it [replaced its 4-wide `Qbvh` with a new `Bvh`](https://github.com/dimforge/parry/blob/master/CHANGELOG.md) that has binned and PLOC builders, partial refit and incremental optimisation. PLOC builds bottom-up from Morton order. Its GPU versions are [PLOC++](https://diglib.eg.org/handle/10.1145/3543867) and [H-PLOC](https://gpuopen.com/download/publications/HPLOC.pdf).

## Shells, lumps and mass properties

| Whole-body sweep, 100k faces | Faces in order, ms | Faces shuffled, ms |
|---|---|---|
| Breadth-first search for shells | 0.48 | 2.81 |
| Union-find for shells | 0.76 | 5.39 |
| Sum of 10 mass moments per face | 0.23 | not measured |

A dynamic connectivity structure is not worth building. A full sweep costs half a millisecond. A [2025 comparison](https://arxiv.org/abs/2501.02278) of the published structures found that "the current solutions are not ready to be deployed in systems as is".

A local rule covers small edits. When an edit cuts a shell along a ring, start one search on each side and advance them in turn. If they meet, the shell is whole. If one runs out, it is a new shell, and the cost was proportional to it. With more than two pieces, start one search from every changed face. Proposition 4 of [note 15](15-theory-structures.md) proves that this finds every new shell.

For mass properties, adding and subtracting face contributions from a running total drifts, and the result depends on edit history. Instead, cache one sum per 64-face chunk, recompute the changed chunks, and add the chunk sums in a fixed order. At 100k faces that is about 1,560 sums, or 4 µs by arithmetic, and the answer depends only on the body.

## Parallelism

Parasolid is a useful warning. Its v12 manual says that with SMP on, [the order of bodies returned by a boolean may vary](https://www.q-solid.com/Parasolid_Docs/chapters/fd_chap.59.html), and so may the body that inherits the target's tag. That manual is old. Current behaviour was not checked. Manifold's maintainers also say that [results can vary between runs when parallelism is on](https://github.com/elalish/manifold/issues/1177).

Repeatable parallel output needs a fixed task split. The benchmark expands the tree pair breadth-first to at least 512 tasks, runs them with rayon, and joins the outputs in task order. The split depends only on the data, so the thread count cannot change the result. Query engines cut work into [small fixed pieces](https://db.in.tum.de/~leis/papers/morsels.pdf) for the same scheduling reason.

| Four threads against one, ms | 1 thread | 4 threads |
|---|---|---|
| Pairs, 10k spheres | 0.066 | 0.496 |
| Pairs, 100k spheres | 0.339 | 0.993 |
| Pairs, 100k dense | 89* | 95* |
| SAH build, 10k | 2.72 | 3.90 |
| SAH build, 100k dense | 53.5* | 23.5 |

This laptop was half busy, so these are not scaling results. They do show that waking the pool costs 0.4 to 0.7 ms here. Work under about 2 ms should stay on the calling thread. The best targets for threads are surface intersection and face splitting, where one task takes far longer than a box test.

Immutable body versions make reads thread-safe without locks. An editor builds a new version while other threads read the old one.

## SIMD in stable Rust

`std::simd` is still nightly-only. rustc 1.100.1 rejects it with E0658, and the [tracking issue](https://github.com/rust-lang/rust/issues/86656) is open. The stable choices are `std::arch`, `wide`, `pulp` and [`fearless_simd`](https://github.com/linebender/fearless_simd), which reached 1.0 in September 2026.

The test evaluates a bicubic Bezier patch with both first derivatives.

| Method | Baseline, ns per point | v3, ns per point |
|---|---|---|
| Scalar | 24.8 | 23.0 |
| `f64x4`, one point, xyzw in the lanes | 21.0 | 9.7 |
| Same, rational | 24.7 | 11.3 |
| `f64x4`, four points per call | 15.3 | 5.9 |

Batching four points is 3.9 times faster than scalar and 1.6 times faster than using lanes for coordinates. Evaluation should therefore take slices of parameters, with a batch of one as the slow case.

`wide` picks its instructions at compile time, so a crate built for baseline x86-64 never uses AVX2. The second test uses no SIMD crate. It writes the same evaluation on plain `[f64; 4]` arrays and compiles the body again under `#[target_feature(enable = "avx2")]`, chosen at run time from a baseline build. These are medians of three runs.

| Build of the same source | ns per point | Output values that differ from baseline |
|---|---|---|
| SSE2 | 12.6 | |
| AVX2 at run time | 6.4 | 0 of 9,216 |
| AVX2 and FMA at run time | 6.0 | 5,513 of 9,216 |

Plain arrays reach the speed of `wide`, dispatch at run time, and keep every bit. FMA saves about 7% and changes 60% of the values.

## Predicates and error bounds

The predicate is `orient3d` on random points.

| Method | ns per call |
|---|---|
| Plain `f64`, no guarantee | 2.41 |
| Semi-static filter, Shewchuk stage A bound | 4.35 |
| Same filter, `f64x4` batch | 1.00 |
| `robust::orient3d` | 4.35 |
| `geometry_predicates::orient3d` | 9.13 |
| Midpoint with a running error bound | 12.6 |
| Interval, widened by `eps * abs(x) + tiny` | 24.5 |
| Interval, `next_down` and `next_up` | 80.6 |

- [Shewchuk's filter](https://www.cs.cmu.edu/~quake/robust.html) costs 1.8 times the unsafe version. In a batch, a filtered test is cheaper than one plain scalar test.
- `robust` is twice as fast as `geometry-predicates` on random and on nearly coplanar points (4.40 against 8.66 ns).
- Widening by a constant is 3.3 times faster than calling `next_up`. The step is at least one unit in the last place, and rounding needs half.
- A midpoint with an error bound is twice as fast again. The constants in the benchmark were chosen by hand and need a proof before use.
- [Bartels and others](https://arxiv.org/abs/2208.00497) generate filters for any polynomial predicate, and also rank interval filters as the slowest and most accurate kind.

| Double-double, v3 | Array, ns | Dependent chain, ns |
|---|---|---|
| `f64` add | 0.65 | 0.50 |
| `f64` multiply | 0.65 | 0.75 |
| Add, accurate version | 2.73 | 6.35 |
| Multiply, Dekker split | 2.38 | 6.70 |
| Multiply, `mul_add` | 1.25 | 5.64 |

In arrays, double-double costs 2 to 4 times `f64`. In a chain, where each step waits for the last, it costs 8 to 13 times. It suits a final Newton step or a filter's second stage, not general evaluation. [Joldes, Muller and Popescu](https://hal.archives-ouvertes.fr/hal-01351529v3) give proven error bounds for these operations.

`mul_add` rounds once on every target, but a build without the FMA feature calls a library function. Its array cost rose from 1.25 to 4.17* ns, against 3.75* ns for Dekker's split.

## The same bits on every machine

Rust's documentation says the precision of functions such as `sin` [varies by platform and Rust version, and can differ within one execution](https://doc.rust-lang.org/std/primitive.f64.html). On Windows, the C runtime [picks FMA3 versions of these functions, with slightly different results](https://learn.microsoft.com/en-us/cpp/c-runtime-library/reference/get-fma3-enable-set-fma3-enable?view=msvc-170).

| Function | `std`, ns | `libm` crate, ns | Results that differ, of 200,000 |
|---|---|---|---|
| Sine and cosine together | 11.0 | 6.2 | 3,331 and 3,301 |
| `atan2` | 8.2 | 8.2 | 11,275 |

Using the `libm` crate costs nothing here. It is plain Rust, so it should give the same bits everywhere, but this was tested on one machine only. [CORE-MATH](https://members.loria.fr/PZimmermann/talks/core-math-fpbench2023.pdf) offers correctly rounded functions, which is a stronger promise because the right answer is unique.

Three other sources of drift need rules:

- The `mul_add` in `wide` fuses on 64-bit ARM and in x86 builds with FMA, and does `(a * b) + c` in other x86 builds. The same source gives different bits on a Mac and a PC. Its `sin_cos` is fast (2.7 ns) but has not been checked for this.
- Rust 1.98 made [`algebraic_add` and its relatives](https://blog.rust-lang.org/2026/08/20/Rust-1.98.0) stable. They let the compiler reorder arithmetic.
- Parry has an `enhanced-determinism` feature, and its [changelog](https://github.com/dimforge/parry/blob/master/CHANGELOG.md) records a release where that feature did not give the same results across platforms. Only a test on several platforms catches this.

## Memory, WASM and the GPU

**Allocation** was not measured. Heartwood's inner loops should reuse buffers from a scratch arena per thread. `SmallVec` suits short lists such as the fins around an edge, where two is the usual count.

**WASM** has 128-bit SIMD, which fits a 4-wide `f32` box test and halves the lanes for `f64`. Browser threads need [cross-origin isolation headers](https://web.dev/articles/webassembly-threads), and [`wasm-bindgen-rayon`](https://docs.rs/crate/wasm-bindgen-rayon/latest) asks for a nightly compiler and a rebuilt standard library. The kernel must be complete on one thread. [Relaxed SIMD](https://groups.google.com/a/chromium.org/g/blink-dev/c/HzLlEGLSx7E) varies by hardware, so it stays off.

**The GPU** is not worth it inside the kernel. The strongest claim found is a [thesis](https://www.escholarship.org/uc/item/59n1g12w) reporting surface intersection more than 50 times faster than ACIS. In that work the GPU finds points on the curve and [the CPU builds the curves](https://mcmains.me.berkeley.edu/pubs/TVCG09krishnamurthyMcMainsEtAl.pdf). WebGPU's shading language also [has no 64-bit float](https://www.w3.org/TR/WGSL/). At 6 ns per point, one P-core evaluates 100 points on each of 100,000 bicubic faces in about 60 ms. Trimming and stitching will dominate tessellation, and those are branch-heavy.

## Evaluation caching and tessellation

A cache should be keyed by geometry id and body version, and live beside the body, not inside surface objects. Immutable geometry then never needs invalidation. Cache Bezier pieces, their boxes, mass moments and face meshes.

For interactive display, mesh each edge once and share the points between its faces, so the mesh has no cracks. It can still cross itself where a wall is thinner than the error of the mesh, and only a test between faces finds that ([note 14](14-theory-meshes.md)). Then mesh faces independently and in parallel. After an edit, only faces whose id changed need a new mesh.

## What Heartwood should take from this

1. **Store topology as `u32` columns** in a two-level copy-on-write vector, with 64 entries per chunk and 32 chunks per page. Write this vector in Heartwood (about 150 lines). Do not use `imbl`.
2. **Hand out chunk slices** for loops over whole columns, and `get(i)` for walks.
3. **Use plain `u32` ids inside and 64-bit slot-and-generation handles at the API.** Check the generation once, on entry.
4. **Renumber a body in face-adjacency order** after import, and after any operation that replaces more than a quarter of its faces. The quarter is a starting guess.
5. **Make a body version an immutable value.** Undo keeps the old value. Do not write a delta log.
6. **Use a 4-wide BVH with `f32` boxes rounded outward**, one face per leaf, 128-byte nodes, in chunks of 16 nodes. Write the box test with SSE, NEON and WASM 128-bit intrinsics from `std::arch`. No AVX is needed.
7. **Build with binned SAH once, then refit paths.** Rebuild a subtree when its surface area has grown by half since its build. The half is a starting guess. Use the Morton build for temporary trees.
8. **Find shells with a two-sided local search**, and use a full breadth-first sweep when more than a few thousand faces changed. Do not add a dynamic connectivity structure.
9. **Cache mass moments per 64-face chunk** and add chunk sums in index order.
10. **Write batch evaluators on `[f64; 4]` arrays**, compiled twice with `#[target_feature(enable = "avx2")]` and chosen at run time. Do not depend on a SIMD crate for this.
11. **Ban FMA, `algebraic_*` and `std` transcendental functions in geometry code** with Clippy's `disallowed-methods`. Allow `mul_add` only to get the rounding error of a product, which is exact and so matches Dekker's split.
12. **Use the `libm` crate** through one Heartwood module, so CORE-MATH ports can replace it later.
13. **Use `robust` for `orient2d`, `orient3d`, `incircle` and `insphere`**, with Heartwood's own batched stage A filter in front. For other predicates, go from a running error bound to double-double, then to exact expansions.
14. **Use rayon behind a feature flag**, with task splits that depend only on the data and outputs joined in task order. Stay on one thread below about 2 ms of estimated work.
15. **Hash the output of every regression model in CI** on Windows, Linux, macOS on ARM and WASM, with 1, 2 and 8 threads. All hashes must match.
16. **Leave the GPU out.** Expose the Bezier pieces so that a viewer can evaluate them on a GPU.

### Ideas beyond the literature worth trying

1. **Structural diff between versions.** Two versions share chunks by pointer, so comparing page pointers finds every changed face without a log. Tessellation, mass properties, checking and a viewer could all use this one function.
2. **Order faces by BVH leaf order.** The topology chunks, the box chunks and the mass sums would then cover the same 64 faces, so one local edit would touch one chunk of each. This may cut the copying per edit several times over.
3. **Hash chunks by content.** With bit-identical arithmetic, a chunk's hash can name it. That would give cached results that survive a restart, shared storage for repeated parts, and a check that two machines agree.
4. **Speculative booleans.** Versions are cheap, so a user interface could compute the likely next result on a spare thread while the user drags, and drop it for 6 µs if it is wrong.
5. **Sort uncertain predicates.** Run the batched filter over a whole face pair, collect the few failures, and solve those together in double-double arrays. Array code costs 2 to 4 times `f64`, and one-at-a-time code costs 8 to 13 times.
6. **Keep the pair list between edits.** After a small edit, only pairs that involve a changed face can change. A live preview of a boolean could update its pair list in microseconds instead of searching both trees again.

## Limits of this note

The scaling of rayon needs a quiet machine. NEON, WASM, allocators, NURBS knot search and trimmed tessellation were not measured. The bodies were synthetic. Several sources were read only as search excerpts or summaries: the GPU papers, PLOC++, H-PLOC, Joldes, CORE-MATH, the Parasolid rollback chapter, the `fearless_simd` release date and the Manifold discussion. The query engine paper was cited from general knowledge. Check them before relying on details beyond what is stated here.
