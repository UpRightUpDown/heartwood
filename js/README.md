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
rustup target add wasm32-wasip1-threads
npm install
npm run build
npm run build:threads
npm pack
```

That makes `heartwood-cad-0.1.0.tgz`, which `npm install` takes by its path. It was tried in Chromium with Vite 8 and webpack 5, which find the module and the worker by themselves, and in Node, Deno and Bun. esbuild and Rollup do not copy files that code refers to. With these, put `dist/heartwood.wasm` on your site and give its address to `load`. The package exports it as `heartwood-cad/heartwood.wasm`.

The module needs a browser from March 2023 or later, because it uses SIMD. A page with a content security policy has to allow `'wasm-unsafe-eval'` for scripts. The types need TypeScript 5.7 or newer.

## Bodies

A `Body` never changes. Every operation gives a new one that shares memory with the old one, so a program can keep every step for undo.

`block`, `cylinder`, `tube`, `cone`, `sphere`, `torus` and `prism` take a place as their last argument: a point, or a frame `{ origin, z, x }`. Drawings become bodies with `extrude`, `revolve` and `pipe`:

```js
import { load } from "heartwood-cad";

const kernel = await load();
const outline = kernel.profile().rectangle([-40, -25], [40, 25], 8);
for (const x of [-30, 30]) for (const y of [-15, 15]) outline.circle([x, y], 3);
const plate = kernel.extrude(outline, 6);
const part = plate.union(kernel.cylinder(8, 20)).subtract(kernel.sphere(5, [0, 0, 20]));
console.log(part.volume.toFixed(1)); // 25544.9
```

Give `subtract` and `union` all bodies at once, one by one or in a list. A thousand holes in one call are many times faster than a thousand calls.

A profile also has `regularPolygon`, corners with a radius in `polygon` and `lineTo`, and arcs with a radius in `arcTo`:

```js
import { load } from "heartwood-cad";

const kernel = await load();
const nut = kernel.profile().regularPolygon([0, 0], 6, { acrossFlats: 18 }).circle([0, 0], 5.1);
console.log(kernel.extrude(nut, 10.8).volume.toFixed(3)); // 2147.898
const plate = kernel.profile().polygon([[0, 0], [40, 0], [40, 20], [0, 20]], 3);
console.log(plate.area.toFixed(3)); // 792.274
```

An argument of the wrong kind is an error and never a guess. The value of a slider is a text, so pass `input.valueAsNumber`.

## Holes

`hole` drills one hole or the same hole at many places, through everything or to a `depth`. `counterbore: [diameter, depth]` makes room for a cylindrical head and `countersink: [diameter, angle]` for a flat one. A place is the point where the hole starts, or a frame whose z axis looks out of the face. `roundPoints` gives points on a circle:

```js
import { load } from "heartwood-cad";

const kernel = await load();
const flange = kernel.cylinder(100, 20).hole(kernel.roundPoints(8, 80), { diameter: 18 });
console.log(flange.faces.length); // 11
const plate = kernel.block(60, 40, 10);
const part = plate.hole([[10, 10], [50, 10]], { diameter: 5.5, counterbore: [10, 5.4] });
console.log((plate.volume - part.volume).toFixed(3)); // 1066.806
console.log(plate.hole([99, 99], { diameter: 5 }).notes.length); // 1
```

`notes` of a body has sentences about the cut, the hole or the intersection that made it. It is empty when all is well, and otherwise names the tools that cut nothing, which nearly always are in the wrong place.

## Choose faces and edges

`findFace` and `findEdge` give the one that you would point at, and `findFaces` and `findEdges` all that fit some conditions. Each gives numbers, for `face`, `edge`, `tag` and the like. `facesSince` gives the faces that an earlier version of the body does not have:

```js
import { load } from "heartwood-cad";

const kernel = await load();
const plate = kernel.block(20, 10, 5);
const part = plate.union(kernel.cylinder(3, 9, [10, 5, 0]));
console.log(part.findFaces({ kind: "plane", normal: [0, 0, 1] }).length); // 2
const [foot] = part.findEdges({ bend: "concave" });
console.log(part.edge(foot).radius); // 3
console.log(part.hole([3, 3], { diameter: 2 }).facesSince(part).length); // 1
```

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

`chord` is the largest distance between a triangle and the true surface, 0.01 mm unless given. Choose it by the size of the part, such as a thousandth of it. A ball of 10 m with the usual chord has millions of triangles.

`draw` gives a body as exact visible and hidden lines, with `toSVG` and `toDXF`, and `image` gives a PNG file. Both take one body or a list:

```js
import { load } from "heartwood-cad";

const kernel = await load();
const part = kernel.block(40, 30, 10).hole([20, 15], { diameter: 8 });
const front = part.draw({ view: "front" });
console.log(front.lines.filter((line) => !line.visible).length > 0); // true
console.log(front.toSVG().startsWith("<svg")); // true
console.log(part.image({ width: 320, height: 240 }).length > 1000); // true
```

## Read files

`read` takes the bytes of a STEP file, a Parasolid file or a file of Heartwood. It gives `parts`, each with its `body` and `name`, and `warnings` about what was left out. An assembly places many parts more than once. `first` is the number of the first part with the same solid, and `at` moves that one onto this one, so a viewer makes triangles once and draws instances:

```js
import { load } from "heartwood-cad";

const kernel = await load();
const screw = kernel.cylinder(2, 10);
const file = kernel.toSTEP([screw, screw.translate([9, 0, 0])]);
const { parts } = kernel.read(file);
const meshes = new Map();
for (const { body, first, at } of parts) {
  if (!meshes.has(first)) meshes.set(first, { mesh: body.mesh(), places: [] });
  meshes.get(first).places.push(at); // three rows of four numbers
}
console.log(`${meshes.size} mesh for ${parts.length} parts`); // 1 mesh for 2 parts
```

With three.js, `new THREE.Matrix4().set(...at, 0, 0, 0, 1)` is the matrix for `InstancedMesh.setMatrixAt`. `kernel.copies(bodies)` tells the same about any bodies. Colours are not read.

**A file of a stranger** can take long, use much memory and hold any text:

- Run the kernel in a worker, with `load(undefined, { memory: 1e9 })` there and a `timeLimit` in the page. [Below](#keep-the-page-responsive) is how. A small file can have a mesh without end.
- `read(file, { maxBodies: 10_000 })` refuses files that place more bodies. 13 kB are enough for 262,144 of them.
- Show names and warnings with `textContent` and never as HTML.

## Free memory

The kernel frees a body at some time after your program has lost it. The browser cannot see how much memory that would give back, so it may wait for long. **During a loop it frees nothing at all**, because it does so only when your program gives way to it. A loop with some hundred thousand cuts fills the memory. There are three ways to be quicker:

- `body.free()` frees one body now.
- `using body = kernel.sphere(3)` frees it at the end of the block, where the language has `using`.
- `kernel.tidy(() => ...)` frees everything that was made inside, except for what the function returns, also inside of lists and objects. `tidyAsync` does it for an async function.

## Mistakes

A call that the kernel refuses throws a `HeartwoodError`. Its `message` says why in plain words, and its `kind` is for your program, such as `"argument"`, `"not-found"`, `"boolean"` or `"step"`.

A mistake inside the kernel (`"internal"`) and a full memory (`"too-large"`) end the kernel. `kernel.lost` is true then, all its bodies are gone, and you have to `load` a new one. The kernel may use 4 GB, or less with `load(undefined, { memory: 5e8 })`. `connect` below starts a new worker by itself.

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

const start = () => new Worker(new URL("part.worker.js", import.meta.url), { type: "module" });
const remote = connect(start, { timeLimit: 10_000 });
const { mesh, volume } = await remote.plate({ width: 80, radius: 6 });
```

Triangles move to the page without a copy, so a mesh that the worker wants to keep has to be copied first. Errors keep their kind. Bodies stay in the worker: `kernel.keep(body)` holds one from one call to the next. The functions may be async, for example to `fetch` a file, and run one after the other.

`remote.latest.plate(...)` is for sliders. While one call runs, only the newest of the others waits, and the promises of those between give `undefined`.

**When something goes wrong.** A call that runs for more than `timeLimit` milliseconds is rejected with an error of the kind `"time"`, and its worker is stopped. A worker whose kernel is lost is stopped as well. Calls that were waiting get an error of the kind `"lost"` and can be sent again. The next call starts a new worker with the function that `connect` got. It knows nothing of what the old one had kept, so let the page send what the worker needs, or read it again. `connect` also takes a worker itself, but then nobody can start another one.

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

With them, the page can load files of other sites only if those allow it. `loadThreads(4, undefined, { memory: 1e9 })` sets a limit on memory. `kernel.close()` ends the threads, and so does a mistake in one of them, which is an error like any other. The results are the same bits with any number of threads.

## Tests

`npm test` runs them in Node, and `npm run test:browser` in Chromium. They compare the package with the C header, and the types with the code.
