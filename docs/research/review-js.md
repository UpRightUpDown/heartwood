# Review of the package for JavaScript

December 2026. This is a review of `js/`, `examples/web`, `bench/web`, `heap.rs` and `mesh.rs` in `crates/heartwood-capi/src`, and [note 22](22-webassembly.md), at commit 3e52f69. Nothing in them was changed. The tests are in [`review.test.mjs`](../../js/test/review.test.mjs). A finding with a sentence in quotes has a test of that name there. It fails today and is marked `todo`, so the run stays green.

**In short.** The handling of memory holds: no body was freed twice, no window or address went stale, and nothing grew over a million calls. The wrapper around it trusts its arguments too much. A number in a string, which is what every slider of a page gives, becomes a radius of a kilometre without an error. Two mistakes that JavaScript itself reports end the kernel. One changed number in a STEP file can keep a worker busy for 90 seconds, or end the kernel, in `mesh`.

The claim that Heartwood is at least 50% faster than every exact kernel holds for the 28 cases of the benchmark. **It does not hold for every case.** brepkit reads a free-form STEP file 2 to 3 times faster and cuts a section 6 times faster, and Golf writes that file 5 times faster. The native benchmark of this project already shows brepkit ahead in the first two, and the web benchmark leaves those cases out.

Grade: **6 of 10**. The reasons are at the end.

## Findings

In the order of the damage they do.

### 1. A string is taken for an address, and the solid is wrong without an error

"a number in a string is that number, or an error"

```js
kernel.cylinder("5", 10).bounds.max; // [1179680, 1179680, 10]
kernel.block("40", 30, 10).volume;   // 353904000 instead of 12000
```

`#place` in `heartwood.js`, line 200, copies a string to the desk and passes its address, whatever the function wants. The module takes the address as an f64. The same happens to `sphere([3])`, `translate(["5", 0, 0])`, `rotate(axis, "0.5")`, `extrude(p, { height: "5" })`, `closerThan(b, "5")`, which says true for bodies that are 90 mm apart, and `check("1e-6")`, which then passes nearly every body.

This is no rare mistake. `input.value` of a slider is a string. The configurator below, written in plain JavaScript with esbuild, showed a volume of 0.0 at every place of the slider, and no error. TypeScript finds it, and `at`, `mesh` options and drawings convert strings by accident, because they go through a `Float64Array`.

**Repair:** let the methods say which arguments are numbers. A function `number(x, what)` that refuses everything but `typeof x === "number"` is enough, called in `block`, `cylinder`, `cone`, `sphere`, `torus`, `prism`, `extrude`, `revolve`, `roundedPath`, `translate`, `rotate`, `scale`, `edgePoint`, `closerThan`, `check`, `locate` and `clashes`. `null`, `undefined` and `true` should be refused as well. Today they are 0, 0 and 1.

### 2. A file with one wrong number gives a solid that is inside out, and its mesh does not end

"a file with one wrong number gives no solid with a negative volume", "the mesh of a body from a file ends or is refused"

Files of `crates/heartwood-step/tests/data` with one number changed:

| File and entity | Change | `read` says | Volume | `mesh({ chord: 0.1 })` |
|---|---|---|---:|---|
| `rational.step` #75 | x from 5 to -1e7 | nothing | -1,996,082 | 91 s and 3.4 GB, then a trap |
| `loose.step` #673 | z from -9.99 to 1e7 | 1.6e-5 off its faces, as before the change | -23,433,534 | 6.6 s and 2.4 GB, then a trap |
| `loose.step` #277 | x from 0.83 to -1e7 | the same | 2,783,015 | 7.6 s and 3.5 GB, then a trap |
| `turned.step` #151 | (0,-1,0) to (0,-1,1) | nothing | -0.000012 | 6.7 s and 4.3 GB, then a trap |
| `turned.step` #66 | z from 4.85 to 1e7 | nothing | 98,804,165 | 16 s and 389 MB |

There are two causes.

- `read` checks with `topo::check`, which does not look at the sign of the volume. `audit` does, and refuses all three with a negative volume. **Repair:** the volume cost up to 64 ms in four of these files and 2.7 s in `turned.step` #151. A solid whose volume is not positive should become a warning and be left out, as the reader of Parasolid files does with other faults.
- `heartwood_io::check` should refuse a mesh that is too large, but `free_points` in `heartwood-io/src/lib.rs` guesses the number of points of a free-form face from four samples in each patch, and counts a sample that is not finite as 0. That is a decision from samples. The mesher then has no limit of its own. The native stack stands in `Rows::outline` and `give_up`, `crates/heartwood/src/mesh/rows.rs` lines 1006 to 1066, which walks over all triangles again for each round. **Repair:** give the mesher the number of points that it may make, and return `TooLarge` when it is reached.

A search with 6,876 damaged STEP files (one to four changes each) found 5 traps, all in the mesher or a boolean, 3 inputs that took longer than 12 s, and 20 that took longer than 1.5 s. The review of the interfaces found no hang because it did not mesh.

### 3. A mistake that JavaScript reports ends the kernel

"a mistake in an argument does not end the kernel"

`#run`, line 220, takes every exception for a trap. These are ordinary TypeErrors, thrown before the module did anything:

```js
kernel.sphere(5n);                          // a bigint for an f64
kernel.call("hw_spere", 5);                 // a name that does not exist
kernel.call("hw_tag_faces", b, null, 0, 5, out(types.Counts)); // a number for a u64
```

All bodies are lost after that. `toSTEP({ time: Date.now() })` ends the kernel too: the number becomes the address of a text. **Repair:** only a `WebAssembly.RuntimeError` or a `RangeError` can come out of the module in the middle of its work. Look up the function before the call, and give `pointer` in `layout.js` no numbers.

### 4. A trap in a thread hangs the kernel for ever

"a trap in a thread is an error" (runs with `HEARTWOOD_LARGE=1`)

With `loadThreads(4)` and an almost full memory, `union` never comes back. The thread that needs memory traps, its worker ends, and the kernel sleeps inside of the module until that thread is done. A panic in work that rayon has given to a thread should end the same way, since the module is built with `panic = "abort"`. That was not tried, for want of an input that panics there. In the module without threads the same mistake is an error of the kind "internal". A page cannot tell the hang from long work.

**Repair:** `thread.js` catches what `wasi_thread_start` throws, writes it to a shared slot and wakes the kernel. The kernel sleeps inside of the module, so the import that the C library waits with has to look at the slot. If that is not possible, the readme has to say it, and `serve` could offer a limit of time.

### 5. A full memory is reported as an earlier mistake

"a full memory gives the error that the types name" (large), "a lost kernel does not blame an earlier mistake"

`index.d.ts` says that "too-large" and "room" mean that there is no more memory. In truth a full memory is a trap: the kind is "internal", the kernel is lost, and the message is that of the last error that the caller has caught and forgotten. The program saw `the radius is -1, but must be larger than 1e-7` when 4 GB were used up. Without an earlier error it is `RuntimeError: unreachable`. The panic hook in `fail.rs` writes a sentence, but running out of memory or stack does not go through it.

**Repair:** remember the text that was reported last, and do not use it a second time. When the memory is near 4 GB, say so.

It is easy to get there. **The collector never frees anything during a loop that does not wait.** 70,000 cuts without `free` took 255 MB, and a million calls of `kernel.block(1, 2, 3)` ended the kernel. A slider that moves 2,000 times kept all 2,000 bodies. The readme says "at some time after your program has lost it", which sounds milder than that. It should say that a loop has to use `tidy`.

### 6. Calls to a worker that stay open for ever

| What happens | Test | Cause |
|---|---|---|
| The worker ends with `process.exit`, or somebody calls `terminate` on it | "a worker that ends rejects its calls" | `connect` hears `error` but not `exit` |
| A function throws `null` or `undefined` | "a function that throws null rejects its call" | line 50 of `worker.js` takes the error apart inside of `catch` |
| `serve` and `connect` use a `MessagePort` of a page | "serve and connect start a port" | `addEventListener` needs `port.start()`. The types offer ports |

`remote.close()` in the middle of a call works and rejects everything that waits.

Two more faults of the worker:

- **An async function cannot be served.** `tidy` looks for a promise, but gets a list with the promise in it, so the check never works. The page reads `#<Promise> could not be cloned`. Either wait for it, or say that it is not allowed. A viewer that wants to `fetch` in its worker meets this first. The types accept the function and promise a `Promise<Promise<number>>`.
- **One uncaught error in the worker**, for example from a timer, makes `connect` refuse every later call, although a worker of a page goes on after it. The page has to make a new one.

After an error of the kind "internal", `serve` answers every call with the same error. The readme says to `load` a new kernel, but with `serve` nobody can. The page has to close the worker and start another. That sentence is missing.

### 7. Numbers of faces that are not whole name another face

"only a whole number names a face"

`body.face(NaN)`, `face(null)` and `face(undefined)` give face 0, `face(1.9)` gives face 1, and `face(2 ** 32)` gives face 0. `body.face(hit?.face)` on a miss colours face 0. A `tag` beyond 64 bits keeps its last 64: `2n ** 64n + 5n` becomes 5 ("a tag that does not fit is refused").

### 8. `tidy` frees what it is given back

"tidy keeps what `read` returns", "tidy keeps a drawing in an object"

`kernel.tidy(() => kernel.read(file))` is the first thing one writes for a viewer, and all its bodies are freed, because `tidy` looks one level deep and `parts` is on the second. The same goes for a path or a profile inside of an object, and for a `Map`. **Repair:** walk through the result as `buffers` in `worker.js` does.

### 9. A small file can place 262,144 bodies

"read says how often a solid is placed"

A file of 13 kB with nested `MAPPED_ITEM`s makes 262,144 bodies. `read` alone takes 1.2 s and 73 MB, because the copies share their solid. A page that meshes each one, as a viewer does, has no chance: 1,000 copies of a plate with 256 holes, a file of 0.3 MB, already took 4.4 s and 14 million triangles. `read` does not say which bodies are copies of one solid, so the page cannot draw instances, and it has no limit to set. The kernel knows both. Honest files gain most: an assembly with 1,000 screws is meshed 1,000 times today.

### 10. The rest

- **Heavy Parasolid files.** A rounded elliptic can with 4 faces, a file of 2.9 kB, takes 2.4 s and 291 MB to read and 3.8 s for its volume. With one number changed it was 18 s and 2.3 GB, then 26 s. 6,896 damaged Parasolid files gave no trap and no negative volume.
- **`subtract([a, b])`** says that "the second body is not a live object; it may have been freed" ("a list of tools is understood, or the error says what is wrong"). `kernel.union` takes a list and `body.union` does not, so this happens.
- **No licences in the package** ("the package lists its licences"). `build.mjs` copies them, but `npm pack` leaves out files with these names unless `files` lists them.
- **`npm pack` does not notice a missing module with threads.** Then `heartwood-cad/threads` fails for users.
- **Types** ("the types compile with the library ES2023"). `Symbol.dispose` needs `ESNext.Disposable`, `WebAssembly` is unknown in a project for Node without the library of the DOM, and `Float32Array<ArrayBuffer>` needs TypeScript 5.7. With `skipLibCheck`, which most templates set, none of this shows, but `Source` is then `any`. `loadThreads` takes no promise, and `load` does.
- **`close()` of a remote with a port** calls `terminate`, which a port does not have ("close works with a port").
- **`esbuild`** is in `devDependencies` and nothing uses it. It is the only package there that runs a script when it is installed.

## Memory

| Attack | Result |
|---|---|
| Free twice, by hand and by the collector | Harmless. Numbers of objects are not used again before 2^31 of them |
| The collector during a call | Cannot happen. Its callbacks run between tasks, and calls do not wait |
| Use after free, a body of another kernel, an object of another kind | An error each time |
| Windows of `viewMesh` after the memory grew | They have length 0, as documented. Nobody can detach the memory |
| Keeping a window without growth | Reads old bytes, which later calls overwrite. Documented |
| Arguments longer than the desk, and errors after half of them were placed | Given back, also when a later argument is refused |
| Overlapping calls | None found. No code of the page runs while arguments are placed |
| More than 2^32 bytes of results | The kernel refuses the count before the size could wrap |
| Endless recursion of the page through a call | A RangeError, and the kernel goes on, in both forms that were tried |
| 1,000,000 blocks, 1,000,000 errors, 300,000 cuts, 60,000 meshes, 5,000 files, each freed | 1.4 MB before and after |
| The same with threads, 300,000 blocks and 200,000 cuts | 16.8 MB before and after |

`heap.rs` was run natively with four threads that pass blocks to each other, 1.2 million steps with sizes up to 9,000 bytes and alignments up to 64. Every block kept its bytes and its alignment, and `alloc_zeroed` gave zeros. Miri objects under the model of Stacked Borrows: a block goes on the shelf with the pointer that the caller gave back, which may only cover the size that was asked for, and is handed out again for a larger size of the same class. That model is experimental, and the stress test shows no effect of it. A run under Tree Borrows did not finish.

A thread can keep 64 kB for each of 64 sizes, which is 4 MB, and no test measures it.

## Three pages by somebody new

Built from the readme alone, with the packed file, Vite 8.4, webpack 5.114, esbuild 0.28 and Chromium.

| Page | Result |
|---|---|
| Configurator with a slider, TypeScript, three.js, Vite | Worked at the first try, in `vite dev` and in the build. 400 moves of the slider in 2 s gave 198 pictures, and the last one was right. After a refused radius it went on |
| The same in plain JavaScript with esbuild | Volume 0.0 for ever, because of finding 1. Before that, the missing module gave a clear error with its address |
| STEP viewer, webpack | Worked. An empty file, a picture and a file that was cut off gave good sentences. After the files of finding 2 the page needs a new worker, or never hears an answer |
| Tool for Node that writes STEP, STL and GLB | Worked, also from CommonJS |

Threads worked in Vite, in both modes, and in Node, Bun and Deno. The example page moved all its sliders without a refusal. Of the 160 cuts in its own test, 1 is refused.

What is unclear or missing:

- An address that answers with a page instead of the module, as servers of single-page apps do, gives `expected magic word 00 61 73 6d`. "This is not a WebAssembly module" with the address would help.
- A content security policy needs `'wasm-unsafe-eval'`. The readme does not say it.
- Colours of parts are not in what `read` returns, although a viewer needs them first.
- Nothing says how to go on after "internal" with `serve`, that functions of a worker cannot be async, and that a cached mesh cannot be sent twice, since its arrays move.
- `chord: 0.01` as a fixed default makes 6.6 million triangles for a ball of 10 m. A default that follows the size of the body would serve pages better.

## The benchmark

Run again on the same kind of machine (4 cores of a Xeon at 2.1 GHz, Node 22.24), which was about 1.6 times slower today and noisier. All packages in it are the newest on npm.

### Two exact kernels were left out

- **`libcascade` 3.1.0** (October 2026) continues `opencascade.js`, whose beta from 2023 is what the benchmark measures. It has OpenCASCADE 8.0.1.
- **`@margoengine/brep` 1.0.1** (December 2026, Apache-2.0) is a kernel of its own in plain JavaScript, with booleans, masses, meshes and STEP.

| Kernel | Cases done | Mean, Heartwood = 1 | Closest cases |
|---|---:|---:|---|
| brepkit 4.12.12 | 27 | 38 | read plate from STEP 1.6 to 3.8, write it 4.7 |
| springrep 2.6.1 | 28 | 23 | 27 cubes 4.9 |
| libcascade 3.1.0 | 21 | 52 | two blocks 9.2 |
| OCCT 8, occt-wasm | 22 | 55 | two blocks 10 |
| Margo 1.0.1 | 17 | 61 | two blocks 7.7, two balls 8.0 |
| Golf 0.3.6 | 21 | 92 | write plate 4.5 |
| solidcore, formcad 0.40 | 20 | 149 | two blocks 25 |

The limit was 20 s for the last five and 60 s for the first two, so the harder cases are missing for some, and the means are not those of note 22. For Heartwood the slower of two runs counts. The gaps are of the same order as in note 22. One run of brepkit reading the plate came out at 1.6. In five more rounds, one kernel after the other, the medians were 2.1 to 3.8 times those of Heartwood, so that case holds with little room. In the first call brepkit was 1.5 to 2.3 times slower there, so **the claim for the first call is not safe**, and Margo's first cut of two balls was as fast as Heartwood's.

### Where Heartwood is slower

These cases are in `bench/baselines`, but not in `bench/web`. Medians in milliseconds, three or four rounds:

| Case | Heartwood | brepkit | Golf | OCCT 8 |
|---|---:|---:|---:|---:|
| C27, read `wavy-6.step` | 7.5 to 7.9 | **2.4 to 3.7** | 88 to 144 | 46 |
| C27, read `wavy-5.step` | 5.2 to 8.0 | **2.4 to 3.9** | 107 to 113 | 44 |
| Write that part again | 4.2 to 5.6 | **1.4 to 1.7** | **0.97 to 1.05** | 14 |
| C21, section of a Menger sponge | 1.5 to 2.0 | **0.22 to 0.35** | | 53 |

The volumes after reading agree with the exact one to 1.5e-9 (Heartwood), 1.1e-8 (brepkit) and 1e-7 (Golf), and the areas of the section to the last digits. `results/brepkit.json` of the native benchmark says the same: 2.5 ms against 8.2 ms for `wavy-6`, and 0.15 ms against 0.86 ms for the section.

Below the promised factor of 2, but not slower: writing the bracket (brepkit 1.8), making a block (brepkit 1.9), and the distance of two blocks (brepkit 1.3). In distances of round bodies brepkit is faster and wrong, by more than a factor of 4 for two rings, so that does not count.

The work is not quite the same. Heartwood checks each solid that it reads, which is 19% of the time, and settles each edge on its two surfaces, 35%. When it writes, it fits a spline to each curve between two surfaces again, 37%, where the others write the curve that they have read. That is worth its time, but a user sees the time. **What would help:** keep the spline that came from the file with the edge and write it back when the edge has not changed, and start the search for the closest point on a patch (`nurbs/project.rs`, `Search::visit`, 38% of reading) from the point before it.

### Is each comparison fair?

- **Reading STEP:** each kernel reads the file that it wrote itself, from 1.25 to 4 MB. With one file for all, Heartwood stays ahead: 32 ms against brepkit's 62 on Heartwood's file, 41 against 80 on brepkit's, and 51 against 202 on that of OCCT. The benchmark should use one file.
- **Options:** OCCT takes `SetGlue` for solids that only touch. With it, the 27 cubes took 48 ms instead of 82, and the wall 58 instead of 97. It is still 6 times slower than Heartwood. Leaving out the history and the check for inverted solids is worth using as well.
- **Meshes:** with the same options brepkit makes 34,254 triangles for the ball and Heartwood 6,606, and its volume is four times closer. Part of the factor of 34 is that. Heartwood keeps its promise with fewer triangles, which is a merit, but the table should have a column with the number.
- **Meshes of `opencascade.js`** come point by point through its bindings. `StlAPI` writes a file in the memory of the module, which is one call.
- **A mean that leaves out what took longer than 60 s** flatters the slow kernels, as note 22 says.
- **Warm-up, separate processes, checked volumes, time of `free` left out for all:** fair.

### Stacks of boxes

JSCAD is faster, by 4 times for 27 cubes. Manifold is not, in the project's own table (11.5 ms against 4.3) and here:

| Cubes | 8 | 27 | 64 | 125 | 216 |
|---|---:|---:|---:|---:|---:|
| Heartwood, ms | 1.3 | 7.5 | 9.9 | 35 | 63 |
| Manifold | 2.1 | 16 | 32 | 101 | 124 |
| JSCAD | 0.34 | 1.3 | 3.2 | 9.5 | 15 |

`node --cpu-prof` on a module with names, 27 cubes: 98% of the time is in the 26 booleans of `union_all`. Of the whole, `arrange` has 64%, and 28% of the whole is `Arrangement::edge_events` in it, which puts the edges of each body against the faces of the other that they may touch, and so every edge on the common plane against the faces there. `sew` has 19%, of which 7% merge faces that lie on one plane, `split` 7%, `label` 5%, and memory about 6%, which is spread over the others. No step stands out in one union of two blocks, 0.16 ms: that is the price of the general way for a case where a comparison of rectangles would do.

The times above do not grow evenly, and that shows the first repair. 27 cubes take almost as long as 64. `union_all` in `boolean/mod.rs`, line 254, cuts the list at its middle. With 27 cubes that is 13 and 14, so the cut goes through a row, and all later steps work on ragged bodies whose faces meet along many edges. **Cutting between two rows instead**, tried from JavaScript with the same unions in another order, gives the same solids:

| Cubes | 27 | 64 | 125 | 216 | 343 | 512 |
|---|---:|---:|---:|---:|---:|---:|
| Today, ms | 4.9 | 9.2 | 36 | 58 | 106 | 82 |
| Cut between rows | 3.7 | 10.8 | 22 | 39 | 62 | 91 |

The numbers of the second row include up to 511 more calls from JavaScript, so inside of the kernel it would gain more. It does nothing for the wall, whose rows are shifted.

To come level with JSCAD needs more. One arrangement for all bodies at once would find each contact once, where today a face of the first cube goes through up to five steps. A way of its own for two flat faces on one plane whose edges are all straight would replace `edge_events` by an overlay of polygons.

The time grows faster than it has to in another place: n bars across n bars, which have n² contacts, take 2.1, 6.3, 42 and 205 ms for n of 8, 16, 32 and 64. From 16 to 32 that is a factor of 6.7 for four times the contacts.

## Security

- **What can a hostile file do?** It cannot leave the module, which has no imports at all in the usual build. It can take the time of its thread without limit and up to 4 GB (findings 2 and 10), end the kernel (finding 2), and give a page more bodies than it can draw (finding 9). So a page that opens files of strangers has to run the kernel in a worker, with a time limit of its own, and close the worker when it is over. The readme should say this. 1.8 million damaged files of Heartwood's own format did no harm. 94% of them were called "not-found", where "damaged" would be right.
- **Text from the file reaches the page as it is:** names of parts, warnings and messages can hold `<img onerror=...>`. The page has to use `textContent`, and the readme should say so. Names and times that go into a STEP file are escaped well.
- **The worker** calls only its own functions, `toString` and the like are refused, and it trusts the page that made it.
- **Installing** the package runs nothing, and it has no dependencies. `kernel.call` with a number for a pointer reads or writes any place in the memory of the module. That is meant for programmers, but no value from outside should get there. `toSTEP({ time })` lets one through, see finding 3.

## The claims of note 22

| Claim | Holds? |
|---|---|
| 50% faster than every exact kernel, in every case | In its 28 cases, after warm-up. Not for reading, writing and cutting the free-form and Menger cases above |
| In the first call the closest is 2.1 times slower | No. brepkit came to 1.5 when it read the plate, and Margo to 1.0 for two balls |
| Nine kernels, and these are the kernels that run in a browser | Two more are on npm |
| Module of 0.98 MB with Brotli, starts with 1.3 MB of memory | Yes |
| JSCAD wins on stacks of boxes | Yes, by 4 times |
| The first wrapper asked for memory each time, the desk is quicker | Not tried again |
| Threads do not change a bit | The test passes in Node, and a union gives the right volume in Chromium, Bun and Deno |
| "After a panic the module is lost, and the package says so" | Not with threads, where it hangs |

## Tests that are missing

The code was broken on purpose in 19 places, and the tests of the package, without this review, noticed 5. They let these pass: long arguments that are never given back, files in centimetres instead of millimetres, a default chord of 0.1, a tag that ignores its list of faces, a tolerance of `locate` that is ignored, points that do not come in threes, what an inner `tidy` returns, a worker that cannot start, a missing module, a kernel that goes on after a trap, a desk that is never cleared, answers that are copied instead of moved, a second `free` by the collector, which does no harm, and a frame turned by half a turn, which is allowed. The new file covers the first ten.

No test runs in a browser. The checks on GitHub run the module without wasm-opt and never build the one with threads, so its test is always left out there.

## Grade

**6 of 10.** The lower half of the wrapper is right in every attack that was tried: the desk, the lists, the windows, the numbers of objects, the allocator. It works with the bundlers it names, the messages of the kernel are good, and it is much faster than all others for booleans. It loses two points for solids that are silently wrong when an argument is a string, since that is the first mistake of a web page. It loses one for files that hang a page or end the kernel, and one for calls that never come back and errors that blame the wrong thing. Findings 1, 3, 6, 7 and 8 are small repairs in `heartwood.js` and `worker.js`.

## Decisions of this review

- **Tests that need 4 GB** are left out unless `HEARTWOOD_LARGE=1` is set, so that the checks on GitHub do not fail for want of memory.
- **The two added kernels** were measured with an adapter outside of the repository, because the builder should decide about new dependencies of `bench/web`. libcascade: `createInstance` from `libcascade/single/init`, `SetToFillHistory(false)`, `SetCheckInverted(false)`, meshes through `StlAPI.Write`. Margo: `model` in metres, `boolean` for each tool in turn, `meshBodies` with `deflection`.
- **The comparison with OpenCASCADE through Python**, which the brief for reviews asks for, was left out. The reviews of the kernel did it, and here OpenCASCADE ran in WebAssembly.
- **truck** was built but not measured, since it fails on every case.
