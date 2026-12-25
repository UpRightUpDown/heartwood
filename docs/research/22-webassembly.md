# Heartwood in WebAssembly

Research note 22, December 2026. It says how fast and how large the kernel is in a browser, how it compares with the other kernels that run there, what was changed and what each change brought, and what it takes to use several threads.

The benchmark is in [bench/web](../../bench/web), with [all results](../../bench/web/results/table.md). The package for JavaScript is in [js](../../js).

## How the numbers were taken

- A virtual machine with 4 cores of an Intel Xeon and 16 GB of memory, with Linux and nothing else running. Its times differ from those of the laptop in [note 06](06-performance.md).
- The comparison with other kernels was repeated on another virtual machine, a Xeon at 2.8 GHz that others share.
- Node 22.24 with V8 12.4, which compiles WebAssembly as Chrome 124 did. The example page and the threads were also tried in Chromium. Firefox and Safari were not measured.
- Rust 1.97, wasm-opt from Binaryen 134.
- Native times are from the release build with one thread on the same machine.

## Against the other kernels

Eleven kernels ran 33 cases on 25 December 2026, on a slower and less quiet machine than the first run: booleans, plates with up to 1,024 holes, histories of 200 features, meshes, masses, STEP files, a section, and a free-form part. A twelfth, truck, failed on all cases that it has functions for. The review of the package asked for libcascade, Margo, the section and the free-form part. Heartwood ran at the start and at the end, the two runs differ by up to a factor of two, and the slower one counts here. A few cases, in milliseconds after warm-up:

| Case | Heartwood | springrep | brepkit | Margo | OCCT 8, occt-wasm | OCCT 8, libcascade | Golf | Manifold* |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| C1, one hole in a block | 0.14 | 1.07 | 4.02 | 7.05 | 5.71 | 4.59 | 6.30 | 5.22 |
| C4, 100 holes in one call | 4.5 | 61 | 219 | > 60 s | 229 | 290 | 439 | 1016 |
| C4, 1,024 holes in one call | 114 | 3636 | 798 | > 60 s | 3353 | 3769 | 5501 | 14926 |
| C5, one more hole in that plate | 2.1 | 358 | 384 | > 60 s | 987 | 623 | 1034 | 841 |
| C15, mesh of that plate | 29 | 2112 | 705 | > 60 s | > 60 s | > 60 s | > 60 s | – |
| C17, read it from STEP, one file for all but springrep | 89 | 459 | 300 | 422 | 7456 | 7843 | 1241 | – |
| C26, a stack of 27 cubes | 7.7 | 48 | 181 | 136 | 98 | 96 | 690 | 16 |
| C21, section of a Menger sponge | 1.8 | 97 | **0.43** | – | 92 | 73 | – | – |
| C27, read a free-form part | 13 | 203 | **3.8** | **12** | 61 | 62 | 186 | – |
| C27, write that part again | 9.3 | | **1.4** | **4.9** | 19 | 22 | **1.7** | – |
| Mean of all cases, Heartwood = 1 | 1 | 19 | 16 | 22 | 40 | 42 | 50 | 25 |
| Module and scripts, Brotli, MB | 1.21 | | 3.63 | 0.13 | 4.68 | 8.26 | 5.12 | 0.19 |

Manifold works on triangles. "> 60 s" means that the case with its repeats took longer than a minute. The means are geometric and leave out what one of the two cannot do or did not finish, so they flatter a kernel that gave up on the hard cases.

**Others are ahead in three kinds of work.** The goal of 50% in time against every kernel for exact solids does not hold for these:

- **Reading a free-form part.** brepkit is 3.5 times faster. Margo, which is plain JavaScript, is as fast as Heartwood.
- **Writing it again.** brepkit is 6 to 7 times faster, Golf 6 times and Margo twice. OCCT 8 takes 2.0 to 2.6 times as long as Heartwood.
- **The section of the Menger sponge.** brepkit is 4 times faster.

In the other 28 cases every exact kernel takes more than twice as long after warm-up. The closest is brepkit reading the plate, with 3.4 times.

**In the first call the goal does not hold in general.** Most of that time goes into compiling, and Margo has no module to compile: it is as fast as Heartwood for two blocks (C2 and C3) and 1.4 to 2.1 times slower for a ball or a ring in a boolean. brepkit reads the plate 1.7 times slower, Golf writes it 1.9 times slower, and libcascade takes 1.9 times as long for C3. The free-form cases and the section are lost there as well.

**Kernels of triangles are ahead for blocks.** JSCAD stacks 27 cubes in 1.7 ms and builds a wall of 36 bricks in 2.5 ms, where Heartwood takes 7.7 and 16 ms. On two blocks and on the wall Manifold is as fast or a little faster. With round parts both fall far behind, and their results are not exact.

**Meshes:** with the same options brepkit makes 34,254 triangles for the ball, Margo 19,082, OpenCASCADE 9,000 and Heartwood 6,594. A part of each factor in time is that. The mesh of brepkit has a volume that is four times closer.

**Size:** the module is a third of that of the next exact kernel in WebAssembly. It has grown from 0.98 to 1.21 MB since the first run, with the new functions and the reader for Parasolid files. Margo is far smaller, and so is Manifold.

**Memory:** the module starts with 1.4 MB, where OpenCASCADE takes 105 to 134 MB. brepkit starts with as little.

Two results are marked as wrong: opencascade.js and libcascade give the volume of C7 with an error of 2.3e-6. occt-wasm gets the same solid right, so this is most likely the integration of volumes with its default settings and not the solid.

## The same bits

`heartwood-bench digest` prints a hash for each of 9,000 results: bodies, masses, meshes, distances, sections and STEP files. The program also builds for WASI, and `bench/web/digest.mjs` compares its lines with those of the native program. All 9,001 lines are the same, with and without SIMD, with the settings of the module that pages load, and after wasm-opt.

This was to be expected but had to be tested. WebAssembly fixes the result of every operation on numbers except for the bits of a NaN ([specification, 4.3](https://webassembly.github.io/spec/core/exec/numerics.html)), and the kernel uses its own sine and cosine.

The checks on GitHub run it with `node bench/web/digest.mjs`.

Node 22.24 crashed in this test with a segmentation fault when the program opened a file after its memory had grown. A module cannot do that to its host, so the fault is in Node. With `--no-turbo-fast-api-calls` it is gone, and `wasi.mjs` sets that.

## What the module loses against the native build

Compared with the native program on one thread, over the 114 cases of `bench/baselines` that Heartwood can do. The figures are the time in WebAssembly divided by the native time.

| Case | Without SIMD | As in the package |
|---|---:|---:|
| Mean of all cases | 1.26 | 1.19 |
| C1, one hole, 0.02 ms | 2.79 | 2.51 |
| C4, 1,024 holes one after another | 1.23 | 0.99 |
| C5, one more hole | 0.96 | 0.73 |
| C9, Menger sponge of level 3 | 1.46 | 1.23 |
| C13, free-form slabs | 1.35 to 1.59 | 1.32 to 1.53 |
| C15, mesh of the plate | 1.07 | 1.03 |
| C16, 100,000 rays at a plate | 4.17 | 1.19 |
| C17, reading STEP | 1.81 | 1.48 |

Free-form surfaces lose the most of the larger cases, because the native build uses AVX there, with four numbers at a time, and WebAssembly has two. Very short cases look worse than they are: V8 is still replacing its first, quick translation of a function by a better one while they run. After a few thousand calls C1 takes 0.026 ms.

A profile of the module is flat. No function outside of the kernel's own steps has more than 7%, and no loop was found that SIMD does not reach and that matters. What would make the module faster now makes the native build faster as well.

## What was tried

Times are geometric means over 28 cases, compared with the line before the change. Sizes are those of the module alone.

| Module | Size | gzip | Brotli | Time |
|---|---:|---:|---:|---:|
| Before: level 3, no SIMD | 4.46 MB | 1.47 MB | 1.03 MB | 1 |
| With SIMD | 4.34 MB | 1.45 MB | 1.04 MB | 1.00 |
| And level 2 | 4.06 MB | 1.34 MB | 0.96 MB | 0.99 |
| And vertices without a hash map | 4.06 MB | | | meshes: 0.31, 0.68 and 0.58 |
| And wasm-opt, as in the package | 3.72 MB | 1.33 MB | 0.97 MB | 0.97 |

The last factor comes from one round of short runs, and differences of 3% are within its noise.

**SIMD was never on.** `simd.rs` has had a version for WebAssembly from the start, but Rust does not switch `simd128` on by itself, and no command in the documentation did. Now `.cargo/config.toml` does, so the usual command builds it. The search in the trees of boxes is what gains: 100,000 rays at a plate take 32 ms instead of 111 ms. Most booleans gain nothing that can be told from noise. There is no way to ask for SIMD at run time in one module, so browsers from before March 2023 (Safari 16.4 was the last to get it) cannot load it any more. Two modules would be the other way, and that is not worth it for so few visitors.

**The vertices of a mesh cost three times the mesh.** `hw_mesh_drawing` gives one vertex to each pair of a point and a normal. It found the pairs with a hash map and the slow hash of the standard library. On the plate with 1,024 holes that took 27 of 32 ms. Two arrays of numbers do the same work, in the same order. This helps the C and Python interfaces as well. The GLB writer in `mesh/export.rs` had the same pattern. Both use `Mesh::vertices` now, and the writer takes a fifth of the time for the same bytes: 5.4 instead of 26.6 ms for the plate with 1,024 holes, which takes 3.9 ms to mesh.

**Level 2 instead of 3** makes the module 6% smaller and changes no time.

**wasm-opt** with `-O3` takes off another 8%, mostly by merging equal code and by better use of locals. `-O4` gave nothing more. It is a part of the package build only, so that the build of the page needs nothing but Rust.

## What was tried and left out

- **`opt-level = "s"`**: 23% smaller, 25% slower. With wasm-opt after it, 26% smaller and 21% slower than the module of the package. For a page that cares about the download more than about time this is one line in `Cargo.toml`. It was left out because the module is already far smaller than those of the other exact kernels.
- **Less inlining** (`-inline-threshold`): 100 makes the module 6% smaller and small booleans 2 to 13% slower. 25 makes it 9% smaller and 7% slower.
- **Only the STEP crate for size**: the module grew by 9%, because functions are not inlined across levels.
- **An allocator of its own** with free lists by size, instead of the dlmalloc that Rust uses: 2 to 5% faster on small booleans, up to 12% slower on large ones and 33% on the masses of a plate. dlmalloc takes 3 to 7% of the time, so there is little to win. With threads it is another matter, see below.
- **Relaxed SIMD.** Its fused multiply-add and its minimum may differ from machine to machine. That is the point of it, and it breaks the rule that results are the same bits everywhere.
- **Fused multiply-add at all.** Plain WebAssembly has none.
- **memory64**: pointers of 8 bytes make every structure larger and turn off the trick with which engines leave out the checks of bounds. The gain would be models beyond 4 GiB. The plate with 1,024 holes takes 14 MB.
- **Tail calls** help interpreters. The kernel has no such loops.
- **Exceptions**: unwinding after a panic needs a standard library that is built for it, and that takes nightly Rust. After a panic the module is lost, and the package says so in an error of the kind "internal", also when it was in a thread.
- **Bulk memory** is on since Rust 1.87, and copies use it.
- **Panics and formatting** are small. All data of the module, with every message, is 97 kB of 4 MB. Leaving the messages out takes nightly Rust.
- **Profiles for the optimiser** (PGO) were not tried. The runtime that records them does not exist for WebAssembly, and names in a native profile do not match those of another target.

## Where the size comes from

The code is 98% of the module. The STEP crate has 15% of it, intersections of free-form surfaces 10%, and the rest is spread thinly: the largest function has 1.7%. So no single part can be removed to make the module much smaller. A page that needs no STEP files could do without that crate, if it became a feature of `heartwood-capi`.

## Between JavaScript and the module

A call from JavaScript into a module takes some nanoseconds. What costs is what the wrapper does around it. The first wrapper asked the kernel for memory for each argument and gave it back after the call. The new one puts arguments on a desk of 64 kB that it asks for once. Lists that fit there take one call instead of two.

| Call | Before | Now |
|---|---:|---:|
| Make a block and free it | 5.5 µs | 4.3 µs |
| The numbers of 1,030 faces | 8.6 µs | 2.9 µs |
| All edges of the plate as lines | 60 ms | 14 ms |

These are times for the whole call, with the kernel's part.

Triangles are copied out of the module once, into arrays that belong to the page. The copy is about a tenth of the time for the mesh, and only a copy can go from a worker to the page without another one. `viewMesh` leaves the copy out. Its arrays are windows into the memory of the module, which are gone as soon as the memory grows, so they are only valid while a function runs.

## Threads

Rust has a target with threads and a standard library that is built for them, on the stable release: `wasm32-wasip1-threads`. Rayon works there as it is. So the kernel needs no new dependency and no nightly Rust. `js/src/threads.js` and `js/src/wasi.js` give the module the few functions of WASI that it asks for, in about 200 lines.

These things took time to find, and they are the reasons for the odd parts of the code:

- **A library has to start the C library by hand.** Without `__wasi_init_tp` the first thread waits for ever when it makes another one. The function is there, and the linker has to be told to export it. Exporting `__wasm_call_ctors` as well keeps the linker from wrapping each function in code that runs all constructors again.
- **The instance of the kernel has to be the first over its memory.** The first instance gets the variables of the main thread. When a worker came first, the kernel had no proper place for its own variables, and the first error had no text.
- **Workers have to be there before the kernel needs them.** A new worker starts only when the thread that made it goes back to its event loop, and that one is waiting for the worker.
- **The page itself must not wait**, so the kernel has to run in a worker, and the page must be [cross-origin isolated](https://developer.mozilla.org/docs/Web/API/Window/crossOriginIsolated) by two headers. Without that a browser has no shared memory. A page that loads images or scripts of other sites may not work with these headers.
- **The C library has one lock around its memory.** With it, uniting 216 cubes took 29 to 42 ms with any number of threads. `crates/heartwood-capi/src/heap.rs` keeps up to 64 kB of free blocks of each size for each thread, and is only in this module.

Least times in milliseconds, in Node on 4 cores:

| Threads | None, usual module | 1 | 2 | 3 | 4 |
|---|---:|---:|---:|---:|---:|
| One hole in a block | 0.020 | 0.021 | 0.022 | 0.021 | 0.022 |
| 1,024 holes in one call | 21.5 | 26.4 | 24.6 | 25.5 | 23.4 |
| Unite 216 cubes | 30.4 | 32.7 | 20.0 | 15.1 | 11.1 |
| Unite 400 bricks | 64.6 | 71.1 | 42.5 | 31.5 | 25.9 |
| Mesh of the plate | 10.2 | 14.3 | 11.9 | 12.2 | 10.3 |
| All hits of 100,000 rays at a ring | 89.3 | 94.4 | 52.4 | 37.5 | 28.7 |

Large unions and many rays gain 2.5 to 3.1 times with four threads, as in the native build. A cut in one body has little to share and gains nothing. A module with threads is 9% larger and takes 60 ms to start. That is why it is an option and not the default.

`hw_first_hits` works on one thread, also in the native library. `query::rays_many` has the threads and is used for all hits.

## Faults of the kernel

Found with the example page, at random places of the hole:

**A cylinder that leans and just grazes a hole is refused.** The smallest input is a block (-20,-20,0) (20,20,5), without the cylinder (0,0,-1) r 1 h 7 along z, without the cylinder with base (-1,14.86,-60) and axis (0.05,0,1), r 14 and h 120. The answer is `BooleanError::Labels`, "contradictory evidence about face 0 of the first or second body", which `states` in `crates/heartwood/src/boolean/label.rs` reports at line 47. The two cylinders overlap by 0.006 mm at the bottom of the block and are 0.03 mm apart at the top, so their common curve is one short arc that begins and ends on the bottom plane.

- All orders fail: both cylinders in one call, one after the other, and the other one first.
- Uniting the two cylinders first and then cutting works, and gives 5739.0206.
- The intersection of the two cylinders alone works.
- Of 18,000 such grazing cuts, 372 were refused. A shift of 0.001 mm does not help.

No solid was wrong. A stack of 1,000 cubes is refused as well, which [the cases](../../bench/baselines/cases.md) know as C26.

## Tests in a browser

`npm run test:browser` in the folder `js` runs the tests of the package in Chrome or Chromium: solids, methods, workers, limits and threads, 58 tests in 20 seconds with the module of the package. The files are those that Node runs. `test/browser/run.mjs` is a small server that puts a few modules in the place of those that only Node has, and the page sends back what each test said. It also opens the page of `examples/web`, moves a slider and waits for the new volume. Nothing has to be installed, because the machines of GitHub have Chrome.

This found a fault that Node hides: a worker of a page loses the messages that come before it listens, see [the repairs](js-repairs.md#found-on-the-way).

This is what the checks on GitHub need in `.github/workflows/ci.yml`. The module with threads is built nowhere there today, so its tests are left out:

```yaml
      # In the job `web`. Add wasm32-wasip1-threads to the targets of `rustup`.
      - name: Build the package with threads, and test both in Node and in Chrome
        run: node build.mjs && node build.mjs --threads && npm test && npm run test:browser
        working-directory: js
```

## Limits

- **Memory.** A module makes its own memory, and a page cannot limit it. So `crates/heartwood-capi/src/limit.rs` counts what the kernel asks for and refuses what is beyond the limit. The kernel stops then, as it does at 4 GB, and the error says why. Cuts with one tool and with 100 and a stack of 27 cubes take 0.997 to 1.011 of the time they took without the count. The module with threads gets its memory from JavaScript, where the limit is one number.
- **Time.** Nobody can interrupt a module. `connect` ends the worker of a call that takes too long and starts another one for the next call.
- **A thread that stops.** The kernel sleeps with an instruction, `memory.atomic.wait32`, until its threads wake it, and slept for ever when one of them had trapped. Rust has no way to sleep otherwise. `awaken` in `js/optimise.mjs` therefore writes the module as text, puts a call of JavaScript in the place of each of the nine instructions, and turns it back into a module. That function sleeps for a tenth of a second at most and then looks whether all threads are there.

## Sources

- [WebAssembly core specification 3.0](https://webassembly.github.io/spec/core/), numerics, and the [proposals](https://github.com/WebAssembly/proposals) for relaxed SIMD, memory64 and threads.
- [The rustc book, wasm32-wasip1-threads](https://doc.rust-lang.org/rustc/platform-support/wasm32-wasip1-threads.html) and [wasm32-unknown-unknown](https://doc.rust-lang.org/rustc/platform-support/wasm32-unknown-unknown.html).
- [MDN, SharedArrayBuffer](https://developer.mozilla.org/docs/Web/JavaScript/Reference/Global_Objects/SharedArrayBuffer), on isolation.
- The documentation of [Binaryen](https://github.com/WebAssembly/binaryen).
