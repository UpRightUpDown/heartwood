# Heartwood for JavaScript

Solid modelling with exact boundaries, in a page, a worker, Node, Deno and Bun. The kernel is one WebAssembly module without dependencies.

```js
import { load } from "heartwood-cad";

const kernel = await load();
const block = kernel.block(40, 30, 10);
const hole = kernel.cylinder(5, 10, [20, 15, 0]);
const part = block.subtract(hole);
console.log(part.volume); // 11214.601836602551
console.log(part.faces.length); // 7
```

Lengths are millimetres and angles are radians.

## Get started

The package is not on npm yet. Build it in this folder, which needs [Rust](https://rustup.rs) and Node 22.3 or newer:

```console
rustup target add wasm32-unknown-unknown
npm install
npm run build
npm pack
```

That makes `heartwood-cad-0.1.0.tgz`, which `npm install` takes by its path. It was tried in Chromium with Vite 8 and webpack 5, which find the module and the worker by themselves, and in Node, Deno and Bun. esbuild and Rollup do not copy files that code refers to. With these, put `dist/heartwood.wasm` on your site and give its address to `load`. The package exports it as `heartwood-cad/heartwood.wasm`.

The module needs a browser from March 2023 or later, because it uses SIMD.

## Bodies

A `Body` never changes. Every operation gives a new one that shares memory with the old one, so a program can keep every step for undo.

`block`, `cylinder`, `cone`, `sphere`, `torus` and `prism` take a place as their last argument: a point, or a frame `{ origin, z, x }`. Drawings become bodies with `extrude`, `revolve` and `pipe`:

```js
import { load } from "heartwood-cad";

const kernel = await load();
const outline = kernel.profile().rectangle([-40, -25], [40, 25], 8);
for (const x of [-30, 30]) for (const y of [-15, 15]) outline.circle([x, y], 3);
const plate = kernel.extrude(outline, 6);
const part = plate.union(kernel.cylinder(8, 20)).subtract(kernel.sphere(5, [0, 0, 20]));
console.log(part.volume.toFixed(1)); // 25544.9
```

Give `subtract` and `union` all bodies at once. A thousand holes in one call are many times faster than a thousand calls.

`src/index.d.ts` describes everything there is: masses, distances, sections, faces and edges, rays, meshes, and STEP files. Functions of the C interface that have no method yet are reached by name, with [`heartwood.h`](../crates/heartwood-capi/include/heartwood.h) as their manual:

```js
import { load, out, types } from "heartwood-cad";

const kernel = await load();
const box = kernel.call("hw_bounds", kernel.sphere(2), out(types.Box));
console.log(box.max[0]); // 2
```

## Draw a body

`mesh` gives typed arrays that a graphics card takes as they are, and `lines` gives the edges. With three.js:

```js
const { positions, normals, indices } = part.mesh({ chord: 0.05 });
const geometry = new THREE.BufferGeometry();
geometry.setAttribute("position", new THREE.BufferAttribute(positions, 3));
geometry.setAttribute("normal", new THREE.BufferAttribute(normals, 3));
geometry.setIndex(new THREE.BufferAttribute(indices, 1));
```

`viewMesh` gives the same arrays without a copy, as windows into the memory of the kernel that are open while a function runs.

## Free memory

The kernel frees a body at some time after your program has lost it. The browser cannot see how much memory that would give back, so it may wait for long. There are three ways to be quicker:

- `body.free()` frees one body now.
- `using body = kernel.sphere(3)` frees it at the end of the block, where the language has `using`.
- `kernel.tidy(() => ...)` frees everything that was made inside, except for what the function returns.

## Mistakes

A call that the kernel refuses throws a `HeartwoodError`. Its `message` says why in plain words, and its `kind` is for your program, such as `"argument"`, `"not-found"`, `"boolean"` or `"step"`. After an error of the kind `"internal"` the kernel is lost, and you have to `load` a new one.

## Keep the page responsive

A long boolean stops everything else in its thread, so run the kernel in a worker. The worker says what it can do:

```js
// part.worker.js
import { load } from "heartwood-cad";
import { serve } from "heartwood-cad/worker";

serve(load(), {
  plate(kernel, { width, radius }) {
    const part = kernel.block(width, 30, 10).subtract(kernel.cylinder(radius, 10, [15, 15, 0]));
    return { mesh: part.mesh(), volume: part.volume };
  },
});
```

The page calls that by name and gets a promise:

```js
// page.js
import { connect } from "heartwood-cad/worker";

const worker = new Worker(new URL("part.worker.js", import.meta.url), { type: "module" });
const remote = connect(worker);
const { mesh, volume } = await remote.plate({ width: 80, radius: 6 });
```

Triangles move to the page without a copy, and errors keep their kind. Bodies stay in the worker: `kernel.keep(body)` holds one from one call to the next. `remote.latest.plate(...)` is for sliders. While one call runs, only the newest of the others waits, and the promises of those between give `undefined`.

[`examples/web`](../examples/web) is a whole page that works like this.

## Several threads

One thread is enough for most parts, and a cut in a large part does not get faster with more. Large unions and many rays do: joining 400 bricks took 65 ms with one thread and 26 ms with four. The option has a module of its own, which `npm run build:threads` builds after `rustup target add wasm32-wasip1-threads`:

```js
// part.worker.js
import { loadThreads } from "heartwood-cad/threads";
import { serve } from "heartwood-cad/worker";

serve(loadThreads(4), { /* as above */ });
```

It asks for two things in a page. The kernel has to run in a worker, and the server has to send these headers with the page, or the browser does not share memory between threads:

```http
Cross-Origin-Opener-Policy: same-origin
Cross-Origin-Embedder-Policy: require-corp
```

With them, the page can load files of other sites only if those allow it. `kernel.close()` ends the threads. The results are the same bits with any number of threads.

## Tests

`npm test` runs them. They compare the package with the C header, and the types with the code.
