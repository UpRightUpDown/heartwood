# Heartwood in WebAssembly

Research note 22, December 2026. It says how fast and how large the kernel is in a browser, how it compares with the other kernels that run there, what was changed and what each change brought, and what it takes to use several threads.

The benchmark is in [bench/web](../../bench/web), with [all results](../../bench/web/results/table.md). The package for JavaScript is in [js](../../js).

## How the numbers were taken

- A virtual machine with 4 cores of an Intel Xeon and 16 GB of memory, with Linux and nothing else running. Its times differ from those of the laptop in [note 06](06-performance.md).
- Node 22.24 with V8 12.4, which compiles WebAssembly as Chrome 124 did. The example page and the threads were also tried in Chromium. Firefox and Safari were not measured.
- Rust 1.97, wasm-opt from Binaryen 134.
- Native times are from the release build with one thread on the same machine.

## Against the other kernels

(The table "rivals" follows when the benchmark has finished.)

## The same bits

`heartwood-bench digest` prints a hash for each of 9,000 results: bodies, masses, meshes, distances, sections and STEP files. The program also builds for WASI, and `bench/web/digest.mjs` compares its lines with those of the native program. All 9,001 lines are the same, with and without SIMD, with the settings of the module that pages load, and after wasm-opt.

This was to be expected but had to be tested. WebAssembly fixes the result of every operation on numbers except for the bits of a NaN ([specification, 4.3](https://webassembly.github.io/spec/core/exec/numerics.html)), and the kernel uses its own sine and cosine.

The checks on GitHub do not run this test yet. This job for `.github/workflows/ci.yml` would do it, and the other package tests with it:

```yaml
      # In the job `web`, after `node examples/web/test.mjs`:
      - run: rustup target add wasm32-wasip1 --toolchain "$RUSTUP_TOOLCHAIN"
      - run: node bench/web/digest.mjs
```

Node 22.24 crashed in this test with a segmentation fault when the program opened a file after its memory had grown. A module cannot do that to its host, so the fault is in Node. With `--no-turbo-fast-api-calls` it is gone, and `wasi.mjs` sets that.

## What the module loses against the native build

(The table "native" follows when the benchmark has finished.)

## What was tried

Times are geometric means over 28 cases, compared with the line before the change. Sizes are those of the module alone.

(The table "changes" follows when the benchmark has finished.)

**SIMD was never on.** `simd.rs` has had a version for WebAssembly from the start, but Rust does not switch `simd128` on by itself, and no command in the documentation did. Now `.cargo/config.toml` does, so the usual command builds it. The search in the trees of boxes is what gains: 100,000 rays at a plate take 29 ms instead of 105 ms. Most booleans gain nothing that can be told from noise. There is no way to ask for SIMD at run time in one module, so browsers from before March 2023 (Safari 16.4 was the last to get it) cannot load it any more. Two modules would be the other way, and that is not worth it for so few visitors.

**The vertices of a mesh cost three times the mesh.** `hw_mesh_drawing` gives one vertex to each pair of a point and a normal. It found the pairs with a hash map and the slow hash of the standard library. On the plate with 1,024 holes that took 27 of 32 ms. Two arrays of numbers do the same work, in the same order. This helps the C and Python interfaces as well. `mesh/export.rs` has the same pattern in its GLB writer and was left alone, because others are changing the kernel.

**Level 2 instead of 3** makes the module 6% smaller and changes no time.

**wasm-opt** with `-O3` takes off another 8%, mostly by merging equal code and by better use of locals. `-O4` gave nothing more. It is a part of the package build only, so that the build of the page needs nothing but Rust.

## What was tried and left out

- **`opt-level = "s"`**: 23% smaller, 25% slower. With wasm-opt after it, 26% smaller and 21% slower than the module of the package. For a page that cares about the download more than about time this is one line in `Cargo.toml`. It was left out because the module is already smaller than those of all other exact kernels but one test program.
- **Less inlining** (`-inline-threshold`): 100 makes the module 6% smaller and small booleans 2 to 13% slower. 25 makes it 9% smaller and 7% slower.
- **Only the STEP crate for size**: the module grew by 9%, because functions are not inlined across levels.
- **An allocator of its own** with free lists by size, instead of the dlmalloc that Rust uses: 2 to 5% faster on small booleans, up to 12% slower on large ones and 30% on the masses of a plate. dlmalloc takes 3 to 7% of the time, so there is little to win. With threads it is another matter, see below.
- **Relaxed SIMD.** Its fused multiply-add and its minimum may differ from machine to machine. That is the point of it, and it breaks the rule that results are the same bits everywhere.
- **Fused multiply-add at all.** Plain WebAssembly has none.
- **memory64**: pointers of 8 bytes make every structure larger and turn off the trick with which engines leave out the checks of bounds. The gain would be models beyond 4 GiB. The plate with 1,024 holes takes 14 MB.
- **Tail calls** help interpreters. The kernel has no such loops.
- **Exceptions**: unwinding after a panic needs a standard library that is built for it, and that takes nightly Rust. After a panic the module is lost, and the package says so in an error of the kind "internal".
- **Bulk memory** is on since Rust 1.87, and copies use it.
- **Panics and formatting** are small. All data of the module, with every message, is 97 kB of 4 MB. Leaving the messages out takes nightly Rust.
- **Profiles for the optimiser** (PGO) were not tried. The runtime that records them does not exist for WebAssembly, and names in a native profile do not match those of another target.

## Where the size comes from

The code is 98% of the module. The STEP crate has 15% of it, intersections of free-form surfaces 10%, and the rest is spread thinly: the largest function has 1.7%. So no single part can be removed to make the module much smaller. A page that needs no STEP files could do without that crate, if it became a feature of `heartwood-capi`.

## Between JavaScript and the module

A call from JavaScript into a module takes some nanoseconds. What costs is what the wrapper does around it. The first wrapper asked the kernel for memory for each argument and gave it back after the call. The new one puts arguments on a desk of 64 kB that it asks for once. Lists that fit there take one call instead of two.

(The table "calls" follows when the benchmark has finished.)

Triangles are copied out of the module once, into arrays that belong to the page. The copy is under 5% of the time for the mesh, and only a copy can go from a worker to the page without another one. `viewMesh` leaves the copy out. Its arrays are windows into the memory of the module, which are gone as soon as the memory grows, so they are only valid while a function runs.

## Threads

Rust has a target with threads and a standard library that is built for them, on the stable release: `wasm32-wasip1-threads`. Rayon works there as it is. So the kernel needs no new dependency and no nightly Rust. `js/src/threads.js` and `js/src/wasi.js` give the module the few functions of WASI that it asks for, in about 200 lines.

These things took time to find, and they are the reasons for the odd parts of the code:

- **A library has to start the C library by hand.** Without `__wasi_init_tp` the first thread waits for ever when it makes another one. The function is there, and the linker has to be told to export it. Exporting `__wasm_call_ctors` as well keeps the linker from wrapping each function in code that runs all constructors again.
- **The instance of the kernel has to be the first over its memory.** The first instance gets the variables of the main thread. When a worker came first, the kernel shared address 0 with nothing at all, and the first error had no text.
- **Workers have to be there before the kernel needs them.** A new worker starts only when the thread that made it goes back to its event loop, and that one is waiting for the worker.
- **The page itself must not wait**, so the kernel has to run in a worker, and the page must be [cross-origin isolated](https://developer.mozilla.org/docs/Web/API/Window/crossOriginIsolated) by two headers. Without that a browser has no shared memory. A page that loads images or scripts of other sites may not work with these headers.
- **The C library has one lock around its memory.** With it, uniting 216 cubes took 34 ms with any number of threads. `crates/heartwood-capi/src/heap.rs` keeps up to 64 kB of free blocks of each size for each thread, and is only in this module.

(The table "threads" follows when the benchmark has finished.)

The threads bring the same factor as in the native build, and the same limit: a cut in one body has little to share. A module with threads is 9% larger and takes 60 ms to start. That is why it is an option and not the default.

`hw_first_hits` works on one thread, also in the native library. `query::rays_many` has the threads and is used for all hits.

## Faults of the kernel

Found with the example page, at random places of the hole:

**A cylinder that leans and just grazes a hole is refused.** The smallest input is a block (-20,-20,0) (20,20,5), without the cylinder (0,0,-1) r 1 h 7 along z, without the cylinder with base (-1,14.86,-60) and axis (0.05,0,1), r 14 and h 120. The answer is `BooleanError::Labels`, "contradictory evidence about face 0 of the first or second body", which `states` in `crates/heartwood/src/boolean/label.rs` reports at line 47. The two cylinders overlap by 0.006 mm at the bottom of the block and are 0.03 mm apart at the top, so their common curve is one short arc that begins and ends on the bottom plane.

- All orders fail: both cylinders in one call, one after the other, and the other one first.
- Uniting the two cylinders first and then cutting works, and gives 5739.0206.
- The intersection of the two cylinders alone works.
- Of 18,000 such grazing cuts, 372 were refused. A shift of 0.001 mm does not help.

No solid was wrong. A stack of 1,000 cubes is refused as well, which [the cases](../../bench/baselines/cases.md) know as C26.

## Sources

- [WebAssembly core specification 3.0](https://webassembly.github.io/spec/core/), numerics, and the [proposals](https://github.com/WebAssembly/proposals) for relaxed SIMD, memory64 and threads.
- [The rustc book, wasm32-wasip1-threads](https://doc.rust-lang.org/rustc/platform-support/wasm32-wasip1-threads.html) and [wasm32-unknown-unknown](https://doc.rust-lang.org/rustc/platform-support/wasm32-unknown-unknown.html).
- [MDN, SharedArrayBuffer](https://developer.mozilla.org/docs/Web/JavaScript/Reference/Global_Objects/SharedArrayBuffer), on isolation.
- The documentation of [Binaryen](https://github.com/WebAssembly/binaryen).
