# Repairs of the package for JavaScript

December 2026. This answers the [review of the package](review-js.md), finding by finding, and says what was added, decided and left open. The [readme](../../js/README.md) shows how to use what is new, and [note 22](22-webassembly.md) has the benchmark.

## The findings of the review

| Finding | What happened |
|---|---|
| 1. A text is taken for an address | Repaired. `js/src/args.js` checks every argument of every method, and says which one is wrong and what came instead. Options with an unknown name are refused as well, since `{ cord: 1 }` did nothing without a word. |
| 2. Inside out solids and meshes without end | The faults are in the reader and the mesher and are still there, see below. A page can now limit memory (`load(undefined, { memory })`), time (`connect(start, { timeLimit })`) and the number of bodies (`read(file, { maxBodies })`), and goes on with a new worker. |
| 3. A mistake that JavaScript reports ends the kernel | Repaired. Only what happens inside the module ends the kernel. |
| 4. A trap in a thread hangs the kernel | Repaired. The build puts a function of the package in the place of the nine instructions with which the module sleeps. It looks ten times a second whether a thread has stopped, and then throws. |
| 5. A full memory is reported as an earlier mistake | Repaired. The allocator remembers that there was no memory, and the error is of the kind "too-large". A sentence that was reported before is not used again. The readme says that a loop frees nothing. |
| 6. Calls to a worker that stay open | Repaired: `exit`, `null` as an error, ports, uncaught errors, async functions, and a lost kernel. |
| 7. Numbers that name another face | Repaired. |
| 8. `tidy` frees what it is given back | Repaired, at any depth, also in maps and sets. |
| 9. A file that places a solid very often | `read` says for each part which one before it is the same solid and how it is moved. |
| 10. The rest | Licences, the check for both modules, the types, `loadThreads` with a promise, `close` with a port and `esbuild` are done. Heavy Parasolid files belong to their reader. |

## Found on the way

- **Calls that a browser loses.** A worker of a page whose script waits for something at its top level, such as `await compile()`, never sees the messages that came before it called `serve`. Its first calls stayed open for ever. Node keeps such messages, so no test in Node could show it. `connect` now asks until the worker answers, and only then sends calls.
- **A stack that is full when a trap is judged.** To find out whether the module had stopped in the middle of its work takes some stack. When there was none left, the error that came out was one of the judge, and a broken kernel would have gone on. Now the next call judges it.

## Decisions

- **Copies and new faces are two new functions of the C interface**, `hw_copies` and `hw_faces_since`, in a file of their own. The kernel knew both and nothing outside could ask. The other way for copies was to compare masses and boxes in JavaScript, which is a guess.
- **`hw_faces_since` compares the surfaces as well as the numbers.** `Body::faces_since` goes by the numbers alone, which is right inside the kernel, where the caller knows that one body was cut from the other. For any other pair it gives an answer that means nothing.
- **The limit on memory counts what the kernel asks for** in an allocator around that of Rust. The memory of the module cannot be limited from outside, because the module makes it. Importing the memory would allow it, but then the module needs something from the page, and today it needs nothing. The cost was measured with the old and the new module in turn: 0.997 to 1.011 of the time.
- **The limit on time is in `connect`** and not in the kernel. Nobody can interrupt a module, so the only sure way is to end its worker. The time runs from when the worker is ready and the calls before are done.
- **`connect` takes a function that starts a worker**, so that it can start another one. A worker itself is still taken.
- **What a cut has to say is in `notes` of its result**, and not in the console as in Python. A page with a slider would fill the console, and a program can show `notes` where people see it. It costs 6 microseconds for each cut.
- **`subtract`, `union` and `intersect` take lists** as well as single bodies, as in Python.
- **Names follow Python**, in the spelling of JavaScript: `findFaces`, `roundPoints`, `regularPolygon`. Options come in an object where Python has names for arguments. `load` in Python is `read` here, as before.
- **Booleans give no report in JavaScript**, because the C interface refuses them so far. `facesSince` answers the most common question.
- **The tests run in a browser without a new dependency.** The other way was Playwright. A small server and any Chrome do the same here.

## Faults that belong to others

1. **The STEP reader accepts solids that are inside out.** `crates/heartwood-step/tests/data/rational.step` with x of `#75` changed from 5 to -1e7 gives a volume of -1,996,082 and no warning, and `turned.step` with `(0.,-1.,0.)` of `#151` changed to `(0.,-1.,1.)` gives -0.0000124. `loose.step` with z of `#673` changed from -9.994582209033675 to 1e7 gives -23,433,534, and the only warning is about edges that are 1.7e-5 mm off, as in the file before the change. `exactness` in `heartwood-io/src/read.rs` and the check of the reader look at the topology, and only `audit` at the sign.
2. **The mesh of the first of these does not end** within 8 seconds at a chord of 0.1, also with the new mesher. `free_points` in `heartwood-io/src/lib.rs` guesses the number of points from four samples in each patch.
3. **A STEP file loses the name of a copy, and holds its solid twice.** Write `sphere(1)` as "a" and the same moved by (9, 0, 0) as "b", and read the file: both are called "a". `Assembly::of_copies` in `heartwood-step/src/tree.rs`, line 118, names the shared solid after the first copy, and the reader prefers the name of a solid to that of its part. The file has a `MANIFOLD_SOLID_BREP` for each of the two parts, so the reader cannot know that they are one.

## What was tested

- `npm test`: 92 tests in 24 seconds in Node 22.24, with the modules of the package. Two are marked `todo`, for faults 1 and 2 above, and one needs 4 GB of memory. It passed when it was run by itself with `HEARTWOOD_LARGE=1`.
- `npm run test:browser`: 58 tests in Chrome, among them the page of `examples/web`. Firefox and Safari were not tried.
- `node examples/web/test.mjs`: 159 cuts on the plate of the example, 1 of 160 refused, and the examples of the readme.
- The package was broken in 24 places on purpose. The tests in Node notice 23 of them. Of these, a number that is taken for the address of a text was missed at first and has a test now. Two others, the ignored limits on memory and on time, end in a loop without end, so `npm test` now stops a file after 120 seconds. The last one, a worker that is asked only once whether it is ready, shows in a browser only, and the test there notices it.

## What is missing

- Heavy Parasolid files, colours of parts and a `chord` that follows the size of the body, from finding 10 and the section on three pages. The first two need the readers.
- JavaScript has no `linearPattern` and the like, which Python has without the C interface, and no `Report`.
- The machine of the benchmark was not quiet, and two runs of Heartwood differ by up to a factor of two. The two runners in Rust read a STEP file of their own in C17, and six cases of JSCAD were not measured for want of time.
- The checks on GitHub do not build the module with threads and do not start a browser yet. [Note 22](22-webassembly.md#tests-in-a-browser) has the lines for that.
